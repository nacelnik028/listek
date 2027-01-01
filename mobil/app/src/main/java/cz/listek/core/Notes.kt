package cz.listek.core

import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.security.MessageDigest
import java.time.LocalDateTime

data class Note(
    /** Název souboru v počítači. */
    val id: String,
    val text: String,
    val marks: List<Mark>,
    /** Milisekundy od roku 1970. */
    val modified: Long,
    /** Otisk podoby, na které se mobil s počítačem naposledy shodly. */
    val base: String?,
    /** Smazaný lístek tu zůstává, dokud se to nedozví počítač. */
    val deleted: Boolean,
) {
    val hash: String by lazy { fingerprint(text, marks) }
    val synced get() = !deleted && base == hash
}

/**
 * Lístky v mobilu, každý ve svém souboru. Píše do nich obrazovka i synchronizace,
 * každá ve svém vlákně, proto je každá změna najednou a na podmínku.
 */
class Notes(private val dir: File) {
    private val notes = HashMap<String, Note>()
    private val moved = HashMap<String, String>()

    /** Poslední podoba lístků, které už jsou pryč i v počítači, aby šly vrátit. */
    private val gone = HashMap<String, Note>()

    /** Volá se po každé změně, z vlákna, které ji udělalo. */
    @Volatile var onChange: (() -> Unit)? = null

    init {
        dir.mkdirs()
        for (file in dir.listFiles().orEmpty()) {
            if (file.extension != "json") continue
            try {
                val note = read(JSONObject(file.readText()))
                notes[note.id] = note
            } catch (_: JSONException) {
                // Poškozený soubor necháváme být, třeba z něj půjde text zachránit.
            } catch (_: IOException) {
            }
        }
    }

    @Synchronized
    fun all(): List<Note> = notes.values.filter { !it.deleted }
        .sortedWith(compareByDescending<Note> { it.modified }.thenByDescending { it.id })

    @Synchronized
    operator fun get(id: String): Note? = notes[id]?.takeIf { !it.deleted }

    /** Všechno včetně smazaných, pro synchronizaci. */
    @Synchronized
    fun everything(): List<Note> = notes.values.toList()

    /** Kam se přestěhoval text, který se v počítači mezitím změnil jinak. */
    @Synchronized
    fun movedTo(id: String): String? = moved[id]

    @Synchronized
    fun freeId(at: LocalDateTime = LocalDateTime.now()): String {
        val name = Dates.id(at)
        val numbered = generateSequence(2) { it + 1 }.map { "${name.removeSuffix(".txt")} ($it).txt" }
        return (sequenceOf(name) + numbered).first { it !in notes && it !in gone }
    }

    /**
     * Uloží stránku a vrátí, pod jakým názvem. [seen] je otisk podoby, kterou stránka naposledy
     * viděla. Když je lístek mezitím jiný, text dostane vlastní nový lístek a nic se nepřepíše.
     */
    fun save(id: String, text: String, marks: List<Mark>, seen: String?): String {
        if (Text.isBlank(text)) return id
        val target = synchronized(this) {
            val known = this[id]
            if (known != null && known.text == text && known.marks == marks) return id
            val copy = moved[id]
            val target = when {
                known == null || known.hash == seen -> id
                copy != null && this[copy]?.hash == seen -> copy
                else -> freeId()
            }
            val base = notes[target]?.base
            write(Note(target, text, marks, System.currentTimeMillis(), base, false))
            target
        }
        onChange?.invoke()
        return target
    }

    fun delete(id: String) {
        synchronized(this) { write((this[id] ?: return).copy(deleted = true)) }
        onChange?.invoke()
    }

    fun restore(id: String) {
        synchronized(this) {
            val note = notes[id] ?: gone.remove(id)?.copy(base = null) ?: return
            write(note.copy(deleted = false))
        }
        onChange?.invoke()
    }

    /** Nový počítač ještě nic neviděl, takže se s ním všechno jen doplní. */
    @Synchronized
    fun forgetComputer() {
        for (note in notes.values.toList()) {
            if (note.deleted) remove(note) else if (note.base != null) write(note.copy(base = null))
        }
    }

    // ------------------------------------------------------------ pro synchronizaci

    /** Vymění [old] za [new], jen když se lístek mezitím nezměnil. `null` znamená žádný lístek. */
    fun swap(id: String, old: Note?, new: Note?): Boolean {
        synchronized(this) {
            if (notes[id] != old) return false
            if (new != null) write(new) else if (old != null) remove(old)
        }
        onChange?.invoke()
        return true
    }

    /** Podoba z počítače zůstane pod původním názvem, ta z mobilu dostane nový. */
    fun fork(mine: Note, theirs: Note): Boolean {
        synchronized(this) {
            if (notes[mine.id] != mine) return false
            val copy = mine.copy(id = freeId(), base = null)
            // Nejdřív kopie: kdyby mobil teď spadl, zůstane text radši dvakrát.
            write(copy)
            write(theirs)
            moved[mine.id] = copy.id
        }
        onChange?.invoke()
        return true
    }

    /** Počítač potvrdil, že má podobu s otiskem [hash]. Mezitím se mohlo psát dál. */
    @Synchronized
    fun confirm(id: String, hash: String) {
        notes[id]?.let { write(it.copy(base = hash)) }
    }

    /** Počítač dal lístek do koše. Kdo ho mezitím vrátil, má ho dál a pošle ho znovu. */
    @Synchronized
    fun buried(id: String, hash: String) {
        val note = notes[id] ?: return
        if (note.deleted && note.hash == hash) remove(note) else write(note.copy(base = null))
    }

    // ------------------------------------------------------------ soubory

    private fun file(id: String) =
        File(dir, hex(MessageDigest.getInstance("SHA-256").digest(id.toByteArray())).take(40) + ".json")

    private fun write(note: Note) {
        val json = JSONObject()
            .put("id", note.id)
            .put("text", note.text)
            .put("marks", marksToWire(note.text, note.marks))
            .put("modified", note.modified)
            .put("base", note.base ?: JSONObject.NULL)
            .put("deleted", note.deleted)
        // Zapíše bokem a přejmenuje, aby vybitá baterie nenechala soubor napůl.
        val file = file(note.id)
        val temp = File(dir, file.name + ".tmp")
        FileOutputStream(temp).use {
            it.write(json.toString().toByteArray())
            it.fd.sync()
        }
        if (!temp.renameTo(file)) throw IOException("Lístek nejde uložit.")
        notes[note.id] = note
    }

    private fun remove(note: Note) {
        file(note.id).delete()
        notes.remove(note.id)
        gone[note.id] = note
    }

    private fun read(json: JSONObject): Note {
        val text = json.getString("text")
        return Note(
            json.getString("id"),
            text,
            marksFromWire(text, json.getJSONArray("marks")),
            json.getLong("modified"),
            if (json.isNull("base")) null else json.getString("base"),
            json.getBoolean("deleted"),
        )
    }
}
