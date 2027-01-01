package cz.listek

import cz.listek.core.Computer
import cz.listek.core.Full
import cz.listek.core.Listing
import cz.listek.core.Mark
import cz.listek.core.Note
import cz.listek.core.Notes
import cz.listek.core.Pen
import cz.listek.core.Put
import cz.listek.core.Sync
import cz.listek.core.fingerprint
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.io.IOException
import java.util.Random

/** Počítač v paměti se stejnými podmínkami, jaké hlídá `src/sync.rs`. */
class FakeComputer : Computer {
    val notes = sortedMapOf<String, String>()
    val bin = mutableListOf<String>()
    var asked = 0
    var before: (() -> Unit)? = null

    /** Kolik otázek ještě projde, než spadne spojení. */
    var breaksAfter = Int.MAX_VALUE

    /** Spadne až potom, co počítač otázku vyřídil, jen odpověď nedojde. */
    var breaksLate = false

    private fun <T> answer(action: () -> T): T {
        asked++
        val broken = breaksAfter-- <= 0
        if (broken && !breaksLate) throw IOException("spojení spadlo")
        val result = action()
        if (broken) throw IOException("odpověď nedošla")
        return result
    }

    private fun hash(id: String) = notes[id]?.let { fingerprint(it, emptyList()) }

    override fun list(known: String?) = answer {
        val digest = notes.toString()
        if (digest == known) null else Listing(digest, notes.keys.associateWith { hash(it)!! })
    }

    override fun get(ids: List<String>) = answer {
        ids.filter { it in notes }.map { Full(it, notes[it]!!, emptyList(), 5, hash(it)!!) }
    }

    override fun put(note: Note, expect: String?): Put {
        before?.also { before = null }?.invoke()
        return answer {
            when {
                note.text == "odmítnutý" -> Put.REFUSED
                hash(note.id) != expect -> Put.CHANGED
                else -> Put.DONE.also { notes[note.id] = note.text }
            }
        }
    }

    override fun delete(id: String, expect: String) = answer {
        if (hash(id) != expect) false else bin.add(notes.remove(id)!!)
    }
}

class SyncTest {
    @get:Rule val folder = TemporaryFolder()
    private val pc = FakeComputer()
    private val phone by lazy { Notes(folder.root) }
    private var sync: Sync? = null

    private fun round() = (sync ?: Sync(phone).also { sync = it }).round(pc)
    private fun write(id: String, text: String) = phone.save(id, text, emptyList(), phone[id]?.hash)
    private fun texts() = phone.all().map { it.text }.sorted()

    @Test
    fun notesMeetOnBothSides() {
        pc.notes["a.txt"] = "z počítače"
        write("b.txt", "z mobilu")
        round()
        assertEquals(listOf("z mobilu", "z počítače"), texts())
        assertEquals(mapOf("a.txt" to "z počítače", "b.txt" to "z mobilu"), pc.notes)
        assertTrue(phone.all().all { it.synced })
        pc.asked = 0
        round()
        round()
        assertEquals(2, pc.asked)
    }

    @Test
    fun changesGoBothWays() {
        pc.notes += mapOf("a.txt" to "a", "b.txt" to "b", "c.txt" to "c", "d.txt" to "d")
        round()
        write("a.txt", "a mobil")
        pc.notes["b.txt"] = "b počítač"
        phone.delete("c.txt")
        pc.notes.remove("d.txt")
        round()
        assertEquals(mapOf("a.txt" to "a mobil", "b.txt" to "b počítač"), pc.notes)
        assertEquals(listOf("a mobil", "b počítač"), texts())
        assertEquals(listOf("c"), pc.bin)
    }

    @Test
    fun bothVersionsSurviveWhenChangedOnBothSides() {
        pc.notes["a.txt"] = "původní"
        round()
        write("a.txt", "mobil")
        pc.notes["a.txt"] = "počítač"
        round()
        assertEquals("počítač", phone["a.txt"]!!.text)
        assertEquals(listOf("mobil", "počítač"), texts())
        assertEquals(listOf("mobil", "počítač"), pc.notes.values.sorted())
        // Rozepsaná stránka ví, kam se její text přestěhoval.
        assertEquals("mobil", phone[phone.movedTo("a.txt")!!]!!.text)
    }

    @Test
    fun sameChangeOnBothSidesIsNotAConflict() {
        pc.notes["a.txt"] = "původní"
        round()
        write("a.txt", "stejně")
        pc.notes["a.txt"] = "stejně"
        round()
        assertEquals(listOf("stejně"), texts())
        assertEquals(1, pc.notes.size)
    }

    @Test
    fun editWinsOverDeleting() {
        pc.notes += mapOf("a.txt" to "a", "b.txt" to "b")
        round()
        write("a.txt", "a upravené")
        pc.notes.remove("a.txt")
        phone.delete("b.txt")
        pc.notes["b.txt"] = "b upravené"
        round()
        assertEquals(mapOf("a.txt" to "a upravené", "b.txt" to "b upravené"), pc.notes)
        assertEquals(listOf("a upravené", "b upravené"), texts())
    }

    @Test
    fun noteDeletedBeforeTheFirstSyncEndsInTheBin() {
        write("a.txt", "omyl")
        phone.delete("a.txt")
        assertEquals(emptyList<String>(), texts())
        round()
        assertEquals(listOf("omyl"), pc.bin)
        assertTrue(pc.notes.isEmpty())
        assertNull(phone["a.txt"])
    }

    @Test
    fun deletedNoteCanComeBack() {
        write("a.txt", "a")
        round()
        phone.delete("a.txt")
        phone.restore("a.txt")
        round()
        assertEquals(mapOf("a.txt" to "a"), pc.notes)
        phone.delete("a.txt")
        round()
        // V mobilu už není, vrátí se ze zprávy na obrazovce.
        phone.restore("a.txt")
        round()
        assertEquals(mapOf("a.txt" to "a"), pc.notes)
        assertEquals(listOf("a"), texts())
    }

    @Test
    fun emptiedFolderDoesNotEmptyThePhone() {
        pc.notes += mapOf("a.txt" to "a", "b.txt" to "b", "c.txt" to "c")
        round()
        pc.notes.clear()
        round()
        assertEquals(listOf("a", "b", "c"), texts())
        assertEquals(3, pc.notes.size)
    }

    @Test
    fun anotherComputerOnlyAdds() {
        pc.notes += mapOf("a.txt" to "a", "b.txt" to "b")
        round()
        phone.forgetComputer()
        sync = null
        pc.notes.clear()
        pc.notes["b.txt"] = "jiné b"
        round()
        assertEquals(listOf("a", "b", "jiné b"), texts())
        assertEquals(listOf("a", "b", "jiné b"), pc.notes.values.sorted())
    }

    @Test
    fun writingDuringSyncIsKept() {
        write("a.txt", "první")
        pc.before = { write("a.txt", "první a druhé") }
        round()
        round()
        assertEquals("první a druhé", pc.notes["a.txt"])
        assertEquals(listOf("první a druhé"), texts())
    }

    @Test
    fun changeInTheMiddleOfSyncIsNotLost() {
        pc.notes["a.txt"] = "původní"
        round()
        write("a.txt", "mobil")
        pc.before = { pc.notes["a.txt"] = "počítač na poslední chvíli" }
        round()
        assertEquals(listOf("mobil", "počítač na poslední chvíli"), pc.notes.values.sorted())
    }

    @Test
    fun openPageNeverOverwritesWhatArrived() {
        pc.notes["a.txt"] = "původní"
        round()
        val seen = phone["a.txt"]!!.hash
        pc.notes["a.txt"] = "počítač"
        round()
        val id = phone.save("a.txt", "rozepsáno", emptyList(), seen)
        assertFalse(id == "a.txt")
        assertEquals(listOf("počítač", "rozepsáno"), texts())
    }

    @Test
    fun writingContinuesInTheCopyAfterAConflict() {
        pc.notes["a.txt"] = "původní"
        round()
        write("a.txt", "mobil")
        val seen = phone["a.txt"]!!.hash
        pc.notes["a.txt"] = "počítač"
        round()
        phone.save("a.txt", "mobil a dál", emptyList(), seen)
        assertEquals(listOf("mobil a dál", "počítač"), texts())
    }

    @Test
    fun refusedNoteDoesNotBlockTheOthers() {
        write("a.txt", "odmítnutý")
        write("b.txt", "b")
        round()
        assertEquals(mapOf("b.txt" to "b"), pc.notes)
        assertFalse(phone["a.txt"]!!.synced)
        pc.asked = 0
        round()
        assertTrue(pc.asked <= 2)
    }

    @Test
    fun notesSurviveRestart() {
        val marks = listOf(Mark(0, 2, Pen.Circle, -5))
        phone.save("a.txt", "😀 text", marks, null)
        phone.save("b.txt", "smazaný", emptyList(), null)
        phone.delete("b.txt")
        folder.newFile("poškozený.json").writeText("{")
        val again = Notes(folder.root)
        assertEquals(phone.all(), again.all())
        assertEquals(marks, again["a.txt"]!!.marks)
        assertNull(again["b.txt"])
        again.restore("b.txt")
        assertEquals("smazaný", again["b.txt"]!!.text)
    }

    @Test
    fun blankTextNeverReplacesANote() {
        write("a.txt", "a")
        assertEquals("a.txt", write("a.txt", " \n[ ] "))
        assertEquals("a", phone["a.txt"]!!.text)
    }

    @Test
    fun noteDeletedRightAfterItArrivedStaysDeleted() {
        pc.notes["a.txt"] = "a"
        round()
        write("b.txt", "b")
        round()
        pc.notes.remove("b.txt")
        round()
        assertEquals(listOf("a"), texts())
    }

    /** Náhodné úpravy na obou stranách i s padajícím spojením. Žádný napsaný text nesmí zmizet. */
    @Test
    fun nothingIsLostWhateverHappens() {
        (0L until 600).toList().parallelStream().forEach { seed ->
            val random = Random(seed)
            val pc = FakeComputer()
            val phone = Notes(File(folder.root, "$seed"))
            var sync = Sync(phone)
            val written = mutableSetOf<String>()
            val deleted = mutableSetOf<String>()
            val replaced = mutableSetOf<String>()
            repeat(60) { step ->
                val id = "${random.nextInt(4)}.txt"
                val text = "$seed/$step"
                when (random.nextInt(8)) {
                    0, 1 -> {
                        phone[id]?.let { replaced += it.text }
                        phone.save(id, text, emptyList(), phone[id]?.hash)
                        written += text
                    }
                    2, 3 -> {
                        pc.notes[id]?.let { replaced += it }
                        pc.notes[id] = text
                        written += text
                    }
                    4 -> phone[id]?.let { deleted += it.text; phone.delete(id) }
                    5 -> pc.notes.remove(id)?.let { deleted += it }
                    else -> {
                        pc.breaksAfter = if (random.nextInt(3) == 0) random.nextInt(8) else Int.MAX_VALUE
                        pc.breaksLate = random.nextBoolean()
                        runCatching { sync.round(pc) }
                        if (random.nextInt(4) == 0) sync = Sync(phone)
                    }
                }
            }
            pc.breaksAfter = Int.MAX_VALUE
            sync.round(pc)
            assertEquals("$seed", pc.notes.toMap(), phone.all().associate { it.id to it.text })
            val missing = written - pc.notes.values.toSet() - deleted - replaced
            assertEquals("$seed", emptySet<String>(), missing)
        }
    }
}
