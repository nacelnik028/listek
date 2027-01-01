package cz.listek.core

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.io.Closeable
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.EOFException
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager

/** Co mobil ví o svém počítači. Kdo má [token], dostane se k lístkům. */
data class Pairing(val addresses: List<String>, val port: Int, val cert: String, val token: String) {
    /** Podle tohohle se počítač pozná při hledání v síti. */
    val mark get() = cert.take(16)

    fun store() = "LISTEK1:${addresses.joinToString("+")}:$port:$cert:$token"

    companion object {
        private val address = Regex("""((25[0-5]|2[0-4]\d|1?\d?\d)(\.(?!$)|$)){4}""")
        private val hex = Regex("[0-9A-F]+")

        /** Přečte QR kód. Cizí kódy vrací jako `null`. */
        fun parse(code: String): Pairing? {
            val parts = code.trim().split(':')
            if (parts.size != 5 || parts[0] != "LISTEK1") return null
            val addresses = parts[1].split('+').filter { it.isNotEmpty() }
            val port = parts[2].toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
            val good = addresses.all { address.matches(it) } && parts[3].length == 64 && parts[4].length == 32 &&
                hex.matches(parts[3]) && hex.matches(parts[4])
            return if (good) Pairing(addresses, port, parts[3], parts[4]) else null
        }

        fun load(stored: String) = parse(stored)
    }

    /**
     * Zeptá se sítě, kde počítač teď je, třeba když mu router změnil adresu. Odpověď může poslat
     * kdokoli, proto se počítač stejně musí prokázat certifikátem až při spojení.
     */
    fun search(socket: DatagramSocket, targets: List<InetAddress>, time: Int = 1_500): Pairing? {
        val question = "LISTEK?$mark".toByteArray()
        for (target in targets) for (port in setOf(port, USUAL_PORT)) {
            try {
                socket.send(DatagramPacket(question, question.size, target, port))
            } catch (_: IOException) {
                // Některé sítě všesměrové zprávy nepustí, zkusíme další.
            }
        }
        val start = "LISTEK!$mark:"
        val until = System.nanoTime() + time * 1_000_000L
        val packet = DatagramPacket(ByteArray(64), 64)
        while (true) {
            val left = (until - System.nanoTime()) / 1_000_000
            if (left <= 0) return null
            socket.soTimeout = left.toInt()
            try {
                socket.receive(packet)
            } catch (_: IOException) {
                return null
            }
            val answer = String(packet.data, 0, packet.length)
            val port = answer.removePrefix(start).toIntOrNull()
            if (!answer.startsWith(start) || port == null || port !in 1..65535) continue
            val address = packet.address.hostAddress ?: continue
            return copy(addresses = (listOf(address) + addresses).distinct().take(4), port = port)
        }
    }
}

private const val USUAL_PORT = 47821

/** Otevřené šifrované spojení s Lístkem v počítači. */
class Link private constructor(private val socket: SSLSocket) : Computer, Closeable {
    private val input = DataInputStream(socket.inputStream.buffered())
    private val output = DataOutputStream(socket.outputStream.buffered())
    var computer = ""
        private set

    /** Adresa, na které se počítač ozval. */
    val address: String get() = socket.inetAddress.hostAddress.orEmpty()

    private fun ask(question: JSONObject): JSONObject = try {
        val body = question.toString().toByteArray()
        output.writeInt(body.size)
        output.write(body)
        output.flush()
        val size = input.readInt()
        if (size !in 0..MAX_ANSWER) throw IOException("Nesmyslně dlouhá odpověď.")
        JSONObject(String(ByteArray(size).also(input::readFully)))
    } catch (e: JSONException) {
        throw IOException("Počítač odpověděl nesrozumitelně.", e)
    } catch (e: EOFException) {
        throw IOException("Počítač spojení zavřel.", e)
    }

    private fun hello(token: String, device: String) {
        val answer = ask(JSONObject().put("op", "hello").put("token", token).put("device", device))
        if (answer.optString("is") != "welcome") throw IOException("Počítač spojení odmítl.")
        computer = answer.optString("computer")
    }

    override fun list(known: String?): Listing? {
        val answer = ask(JSONObject().put("op", "list").put("known", known ?: JSONObject.NULL))
        return when (answer.optString("is")) {
            "same" -> null
            "list" -> understood {
                val notes = answer.getJSONArray("notes")
                val pairs = (0 until notes.length()).map(notes::getJSONArray)
                Listing(answer.getString("digest"), pairs.associate { it.getString(0) to it.getString(1) })
            }
            else -> throw refusal(answer)
        }
    }

    override fun get(ids: List<String>): List<Full> {
        val answer = ask(JSONObject().put("op", "get").put("ids", JSONArray(ids)))
        if (answer.optString("is") != "notes") throw refusal(answer)
        return understood {
            val notes = answer.getJSONArray("notes")
            (0 until notes.length()).map(notes::getJSONObject).map {
                val text = it.getString("text")
                val marks = marksFromWire(text, it.getJSONArray("marks"))
                Full(it.getString("id"), text, marks, it.getLong("modified"), it.getString("hash"))
            }
        }
    }

    override fun put(note: Note, expect: String?): Put {
        val question = JSONObject()
            .put("op", "put")
            .put("id", note.id)
            .put("text", note.text)
            .put("marks", marksToWire(note.text, note.marks))
            .put("modified", note.modified)
            .put("expect", expect ?: JSONObject.NULL)
        return when (ask(question).optString("is")) {
            "done" -> Put.DONE
            "changed" -> Put.CHANGED
            else -> Put.REFUSED
        }
    }

    override fun delete(id: String, expect: String): Boolean {
        val answer = ask(JSONObject().put("op", "delete").put("id", id).put("expect", expect))
        return when (answer.optString("is")) {
            "done" -> true
            "changed" -> false
            else -> throw refusal(answer)
        }
    }

    private fun refusal(answer: JSONObject) = IOException(answer.optString("why").ifEmpty { "Počítač to odmítl." })

    private fun <T> understood(read: () -> T): T = try {
        read()
    } catch (e: JSONException) {
        throw IOException("Počítač odpověděl nesrozumitelně.", e)
    } catch (e: IllegalArgumentException) {
        throw IOException("V počítači je novější Lístek než v mobilu.", e)
    }

    override fun close() = socket.close()

    companion object {
        private const val MAX_ANSWER = 64 * 1024 * 1024
        private const val CONNECT_TIME = 2_000
        private const val ANSWER_TIME = 15_000

        /** Zkusí adresy jednu po druhé. [open] dá nepřipojený soket v síti, kde počítač je. */
        fun connect(pairing: Pairing, device: String, open: () -> Socket): Link {
            var problem = IOException("Počítač v síti není.")
            for (address in pairing.addresses) {
                val plain = open()
                try {
                    plain.connect(InetSocketAddress(address, pairing.port), CONNECT_TIME)
                    plain.soTimeout = ANSWER_TIME
                    plain.tcpNoDelay = true
                    val factory = SSLContext.getInstance("TLS")
                        .apply { init(null, arrayOf(Pinned(pairing.cert)), null) }
                        .socketFactory
                    val secure = factory.createSocket(plain, address, pairing.port, true) as SSLSocket
                    secure.startHandshake()
                    return Link(secure).apply { hello(pairing.token, device) }
                } catch (e: IOException) {
                    plain.close()
                    problem = e
                }
            }
            throw problem
        }
    }

    /** Věří jedinému certifikátu, a to tomu z QR kódu. */
    private class Pinned(private val cert: String) : X509TrustManager {
        override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
            val got = chain?.firstOrNull() ?: throw CertificateException("Chybí certifikát.")
            val print = hex(MessageDigest.getInstance("SHA-256").digest(got.encoded))
            if (print != cert) throw CertificateException("Tohle není tvůj počítač.")
        }

        override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) =
            throw CertificateException("Mobil nikoho nepřijímá.")

        override fun getAcceptedIssuers() = emptyArray<X509Certificate>()
    }
}
