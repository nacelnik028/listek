package cz.listek.core

import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest

/** Barvy se navzájem nahrazují, ostatní tužky můžou být přes ně. Jména jsou i ve zprávách. */
@Suppress("EnumEntryName")
enum class Pen(val layer: Int) { Yellow(0), Pink(0), Green(0), Blue(0), Underline(1), Strike(2), Circle(3) }

/** [seed] určuje sklon a nerovnosti tahu, aby vypadal pořád stejně, i v počítači. */
data class Mark(val start: Int, val end: Int, val pen: Pen, val seed: Int)

/** Totéž co `src/marks.rs`, pozice jsou v UTF-16. */
object Marks {
    /** Nakreslí tah. Je-li celý rozsah už stejným perem označený, tah smaže. */
    fun toggle(marks: List<Mark>, from: Int, to: Int, pen: Pen, seed: Int): List<Mark> {
        if (from >= to) return marks
        val covered = marks.any { it.pen == pen && it.start <= from && to <= it.end }
        val rest = cut(marks, from, to) { it.pen.layer == pen.layer }
        if (covered) return rest
        val (touching, others) = rest.partition {
            it.pen == pen && pen != Pen.Circle && it.start <= to && from <= it.end
        }
        val new = Mark(
            touching.minOfOrNull { it.start }?.coerceAtMost(from) ?: from,
            touching.maxOfOrNull { it.end }?.coerceAtLeast(to) ?: to,
            pen,
            touching.firstOrNull()?.seed ?: seed,
        )
        return (others + new).sortedWith(compareBy({ it.start }, { it.end }))
    }

    fun erase(marks: List<Mark>, from: Int, to: Int) = cut(marks, from, to) { true }

    private fun cut(marks: List<Mark>, from: Int, to: Int, affects: (Mark) -> Boolean): List<Mark> = marks.flatMap { m ->
        when {
            !affects(m) || m.end <= from || to <= m.start -> listOf(m)
            // Půlka kroužku nedává smysl, zmizí celý.
            m.pen == Pen.Circle -> emptyList()
            else -> listOfNotNull(
                m.copy(end = from).takeIf { m.start < from },
                m.copy(start = to).takeIf { to < m.end },
            )
        }
    }

    /** Posune značky podle toho, co se v textu změnilo. */
    fun followEdit(marks: List<Mark>, old: CharSequence, new: CharSequence): List<Mark> {
        if (marks.isEmpty()) return marks
        val (from, oldEnd, newEnd) = difference(old, new) ?: return marks
        return replace(marks, from, oldEnd, newEnd - from)
    }

    /** Kde se texty liší: společný začátek a konce změny v obou. Znaky ze dvou jednotek nepůlí. */
    fun difference(old: CharSequence, new: CharSequence): Triple<Int, Int, Int>? {
        val shorter = minOf(old.length, new.length)
        var from = 0
        while (from < shorter && old[from] == new[from]) from++
        if (from == old.length && from == new.length) return null
        if (from > 0 && old[from - 1].isHighSurrogate()) from--
        var tail = 0
        while (tail < shorter - from && old[old.length - 1 - tail] == new[new.length - 1 - tail]) tail++
        if (tail > 0 && old[old.length - tail].isLowSurrogate()) tail--
        return Triple(from, old.length - tail, new.length - tail)
    }

    /** Posune značky, když se úsek nahradil [inserted] znaky. */
    fun replace(marks: List<Mark>, from: Int, to: Int, inserted: Int): List<Mark> = marks.mapNotNull { m ->
        val shift = inserted - (to - from)
        val start = when {
            m.start >= to -> m.start + shift
            m.start > from -> from + inserted
            else -> m.start
        }
        val end = when {
            m.end <= from -> m.end
            m.end >= to -> m.end + shift
            else -> from
        }
        if (start < end) m.copy(start = start, end = end) else null
    }
}

// ---------------------------------------------------------------- zprávy

/** Ve zprávách jsou pozice ve znacích, protože tak je počítá počítač. */
fun marksToWire(text: String, marks: List<Mark>): JSONArray {
    val out = JSONArray()
    for (m in marks) {
        out.put(
            JSONObject()
                .put("start", text.codePointCount(0, m.start))
                .put("end", text.codePointCount(0, m.end))
                .put("pen", m.pen.name)
                .put("seed", m.seed.toLong() and 0xFFFF_FFFFL),
        )
    }
    return out
}

fun marksFromWire(text: String, wire: JSONArray): List<Mark> {
    val length = text.codePointCount(0, text.length)
    return (0 until wire.length()).map(wire::getJSONObject).mapNotNull { m ->
        val (start, end) = m.getInt("start") to m.getInt("end")
        if (start !in 0 until end || end > length) return@mapNotNull null
        val from = text.offsetByCodePoints(0, start)
        Mark(from, text.offsetByCodePoints(from, end - start), Pen.valueOf(m.getString("pen")), m.getLong("seed").toInt())
    }
}

/** Otisk textu i se zvýrazněním, stejný jako v počítači. */
fun fingerprint(text: String, marks: List<Mark>): String {
    val lines = marks.map { m ->
        val (start, end) = text.codePointCount(0, m.start) to text.codePointCount(0, m.end)
        "$start $end ${m.pen.name} ${m.seed.toUInt()}\n"
    }
    val all = MessageDigest.getInstance("SHA-256")
    all.update(text.toByteArray())
    all.update(0)
    all.update(lines.sorted().joinToString("").toByteArray())
    return hex(all.digest())
}

fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02X".format(it) }
