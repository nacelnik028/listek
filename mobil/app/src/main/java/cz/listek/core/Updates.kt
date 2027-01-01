package cz.listek.core

import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.DigestInputStream
import java.security.MessageDigest

/** Vydaná verze mobilní aplikace. */
data class Release(val code: Int, val sha256: String) {
    val name get() = versionName(code)

    companion object {
        private val hash = Regex("[0-9A-Fa-f]{64}")

        fun parse(text: String): Release = try {
            val json = JSONObject(text)
            Release(json.getInt("code"), json.getString("sha256"))
        } catch (e: JSONException) {
            throw IOException("divná odpověď", e)
        }.also { if (it.code < 1 || !hash.matches(it.sha256)) throw IOException("divná odpověď") }
    }
}

fun versionName(code: Int) = "1.0.$code"

/** Vydání na GitHubu. Připravuje je `.github/workflows/android.yml`. */
class Releases(private val address: String) {
    /** `null`: nic novějšího než [code] nevyšlo. */
    fun newer(code: Int): Release? =
        Release.parse(read("mobil.json") { it.readBytes().decodeToString() }).takeIf { it.code > code }

    /** Uloží aplikaci do [to], jen když dorazila celá a nezměněná. */
    fun download(release: Release, to: File) {
        val part = File("${to.path}.cast")
        try {
            val digest = MessageDigest.getInstance("SHA-256")
            read("listek-${release.name}.apk") { from ->
                part.outputStream().use { DigestInputStream(from, digest).copyTo(it) }
            }
            val hash = digest.digest().joinToString("") { "%02x".format(it) }
            if (!hash.equals(release.sha256, ignoreCase = true)) throw IOException("stažený soubor je poškozený")
            if (!part.renameTo(to)) {
                to.delete()
                if (!part.renameTo(to)) throw IOException("soubor nejde uložit")
            }
        } finally {
            part.delete()
        }
    }

    private fun <T> read(name: String, use: (InputStream) -> T): T {
        val connection = URL("$address/$name").openConnection() as HttpURLConnection
        connection.connectTimeout = 15_000
        connection.readTimeout = 30_000
        connection.useCaches = false
        try {
            if (connection.responseCode != 200) throw IOException("server odpověděl ${connection.responseCode}")
            return connection.inputStream.use(use)
        } finally {
            connection.disconnect()
        }
    }
}

/** Řádek o verzi. [code] mají jen sestavení z GitHubu, [ready] je stažená novější verze. */
fun aboutVersion(code: Int?, ready: Int?, byHand: Boolean): String = when {
    code == null -> "Sestaveno v počítači, samo se neaktualizuje."
    ready == null -> "Verze ${versionName(code)}, aktualizuje se sama."
    byHand -> "Verze ${versionName(code)}. Novější ${versionName(ready)} čeká na tvoje potvrzení."
    else -> "Verze ${versionName(code)}. Novější ${versionName(ready)} se nainstaluje, až aplikaci zavřeš."
}
