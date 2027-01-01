package cz.listek.core

import java.text.Normalizer
import java.util.Locale

/** Hledání bez ohledu na velikost písmen a diakritiku, stejné jako `src/search.rs`. */
object Search {
    private const val MAX_LINE = 160
    private const val LEAD = 24

    /** Řádek do seznamu, [hits] jsou nalezená místa od–do. */
    data class Line(val text: String, val hits: List<Pair<Int, Int>>)

    data class Hit(val id: String, val title: Line, val snippet: Line)

    /** Všechna slova se musí v lístku najít. Shoda v názvu má přednost, jinak zůstává pořadí. */
    fun search(notes: List<Note>, query: String): List<Hit> {
        val words = query.split(Regex("\\s+")).filter { it.isNotEmpty() }.map { Folded(it).chars }
        val (inTitle, inBody) = notes.mapNotNull { find(it, words) }.partition { it.first }
        return (inTitle + inBody).map { it.second }
    }

    private fun find(note: Note, words: List<IntArray>): Pair<Boolean, Hit>? {
        val lines = Text.plainLines(note.text)
        val title = lines.firstOrNull() ?: return null
        val rest = lines.drop(1)
        val foldedTitle = Folded(title)
        val missing = words.filter { foldedTitle.find(it) == null }
        val snippet = if (missing.isEmpty()) {
            rest.firstOrNull()
        } else {
            val body = Folded(rest.joinToString("\n"))
            if (missing.any { body.find(it) == null }) return null
            rest.find { l -> Folded(l).let { line -> missing.any { line.find(it) != null } } }
        }
        return missing.isEmpty() to Hit(note.id, line(title, words), line(snippet ?: "", words))
    }

    /** Zkrátí dlouhý řádek tak, aby bylo první nalezené místo vidět. */
    private fun line(text: String, words: List<IntArray>): Line {
        val folded = Folded(text)
        val hit = words.mapNotNull { folded.find(it)?.first }.minOrNull() ?: 0
        val first = text.codePointCount(0, hit)
        val skip = if (first > 2 * LEAD) first - LEAD else 0
        val from = text.offsetByCodePoints(0, skip)
        val length = minOf(MAX_LINE, text.codePointCount(from, text.length))
        val out = (if (skip > 0) "…" else "") + text.substring(from, text.offsetByCodePoints(from, length))

        val short = Folded(out)
        val merged = ArrayList<Pair<Int, Int>>()
        for (r in words.flatMap { short.findAll(it) }.sortedBy { it.first }) {
            val last = merged.lastOrNull()
            if (last != null && r.first <= last.second) {
                merged[merged.lastIndex] = last.first to maxOf(last.second, r.second)
            } else {
                merged += r
            }
        }
        return Line(out, merged)
    }

    /** Text malými písmeny bez háčků a čárek, s odkazem zpátky na původní místa. */
    private class Folded(text: String) {
        val chars: IntArray
        private val from: IntArray
        private val to: IntArray

        init {
            val (c, a, b) = Triple(ArrayList<Int>(text.length), ArrayList<Int>(), ArrayList<Int>())
            var i = 0
            while (i < text.length) {
                val size = Character.charCount(text.codePointAt(i))
                val low = text.substring(i, i + size).lowercase(Locale.ROOT)
                for (code in Normalizer.normalize(low, Normalizer.Form.NFD).codePoints().toArray()) {
                    if (isCombining(code)) continue
                    c += code
                    a += i
                    b += i + size
                }
                i += size
            }
            chars = c.toIntArray()
            from = a.toIntArray()
            to = b.toIntArray()
        }

        fun find(word: IntArray) = findAll(word).firstOrNull()

        fun findAll(word: IntArray): Sequence<Pair<Int, Int>> = (0..chars.size - word.size).asSequence()
            .filter { at -> word.indices.all { chars[at + it] == word[it] } }
            .map { from[it] to to[it + word.size - 1] }

        private fun isCombining(c: Int) = when (Character.getType(c).toByte()) {
            Character.NON_SPACING_MARK, Character.COMBINING_SPACING_MARK, Character.ENCLOSING_MARK -> true
            else -> false
        }
    }
}
