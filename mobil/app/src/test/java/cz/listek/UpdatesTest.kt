package cz.listek

import cz.listek.core.Release
import cz.listek.core.Releases
import cz.listek.core.aboutVersion
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.SocketException
import java.security.MessageDigest
import kotlin.concurrent.thread

class UpdatesTest {
    @get:Rule val folder = TemporaryFolder()
    private val server = ServerSocket(0, 0, InetAddress.getLoopbackAddress())
    private val releases = Releases("http://127.0.0.1:${server.localPort}/mobil")

    private val program = ByteArray(300_000) { (it * 31).toByte() }
    private val hash = MessageDigest.getInstance("SHA-256").digest(program).joinToString("") { "%02X".format(it) }

    /** Vydání 1.0.7 tak, jak leží na GitHubu. */
    private fun publish(news: String, file: ByteArray = program) {
        val files = mapOf("/mobil/mobil.json" to news.toByteArray(), "/mobil/listek-1.0.7.apk" to file)
        thread(isDaemon = true) {
            while (true) {
                val socket = try { server.accept() } catch (_: SocketException) { break }
                socket.use {
                    val ask = it.getInputStream().bufferedReader()
                    val body = files[ask.readLine().split(' ')[1]]
                    while (ask.readLine().isNotEmpty()) Unit
                    val head = "HTTP/1.1 ${if (body == null) "404 Not Found" else "200 OK"}\r\nContent-Length: ${body?.size ?: 0}\r\nConnection: close\r\n\r\n"
                    it.getOutputStream().run { write(head.toByteArray() + (body ?: ByteArray(0))); flush() }
                }
            }
        }
    }

    @After
    fun stop() = server.close()

    @Test
    fun newerVersionIsFoundAndDownloaded() {
        publish("""{"code":7,"sha256":"$hash"}""")
        val new = releases.newer(6)!!
        assertEquals("1.0.7", new.name)
        val file = folder.newFile("listek.apk")
        releases.download(new, file)
        assertEquals(program.toList(), file.readBytes().toList())
        assertEquals(1, folder.root.list()!!.size)
    }

    @Test
    fun sameOrOlderVersionIsIgnored() {
        publish("""{"code":7,"sha256":"$hash"}""")
        assertNull(releases.newer(7))
        assertNull(releases.newer(8))
    }

    @Test
    fun damagedDownloadIsThrownAway() {
        publish("""{"code":7,"sha256":"$hash"}""", program.copyOf(1000))
        val file = folder.root.resolve("listek.apk")
        assertThrows(IOException::class.java) { releases.download(releases.newer(6)!!, file) }
        assertFalse(file.exists())
        assertEquals(0, folder.root.list()!!.size)
    }

    @Test
    fun strangeAnswerIsAnErrorNotACrash() {
        for (text in listOf("", "<html>", "{}", """{"code":"x","sha256":"$hash"}""", """{"code":7,"sha256":"../$hash"}""", """{"code":-7,"sha256":"$hash"}""")) {
            assertThrows(text, IOException::class.java) { Release.parse(text) }
        }
    }

    @Test
    fun missingReleaseIsAnErrorNotACrash() {
        publish("""{"code":8,"sha256":"$hash"}""")
        assertThrows(IOException::class.java) { releases.download(releases.newer(6)!!, folder.root.resolve("listek.apk")) }
        server.close()
        assertThrows(IOException::class.java) { releases.newer(6) }
    }

    @Test
    fun versionIsExplainedInWords() {
        assertEquals("Sestaveno v počítači, samo se neaktualizuje.", aboutVersion(null, null, false))
        assertEquals("Verze 1.0.6, aktualizuje se sama.", aboutVersion(6, null, false))
        assertEquals("Verze 1.0.6. Novější 1.0.7 se nainstaluje, až aplikaci zavřeš.", aboutVersion(6, 7, false))
        assertEquals("Verze 1.0.6. Novější 1.0.7 čeká na tvoje potvrzení.", aboutVersion(6, 7, true))
    }
}
