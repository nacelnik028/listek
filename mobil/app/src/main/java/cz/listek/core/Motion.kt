package cz.listek.core

/** Krátké pohyby tahů, stejné jako v počítači (`src/motion.rs`). Časy jsou v milisekundách. */
class Motion {
    /** Kdo má v mobilu animace vypnuté, uvidí všechno hned. */
    var on = true
    private var now = 0L
    private val strokes = ArrayList<Move>()

    private sealed interface What {
        /** Tah podle semínka, od kterého znaku se má dokreslit. */
        data class OfMark(val seed: Int, val from: Int) : What

        /** Podtržení nadpisu nebo políčko na řádku, který začíná tímhle znakem. */
        data class OfLine(val start: Int) : What
        data class OfTick(val start: Int) : What
    }

    /** [since] je první snímek, na kterém se pohyb objeví. Než přijde, nic neutíká. */
    private class Move(val what: What, val time: Float, var since: Long = -1)

    private fun progress(m: Move) = if (m.since < 0) 0f else ((now - m.since) / m.time).coerceIn(0f, 1f)

    /** Začátek snímku. `true`: něco se hýbe a je potřeba další. */
    fun advance(time: Long): Boolean {
        now = time
        if (!on) strokes.clear()
        strokes.forEach { if (it.since < 0) it.since = now }
        strokes.removeAll { progress(it) >= 1f }
        return strokes.isNotEmpty()
    }

    fun stop() = strokes.clear()

    /** Rozpohybuje všechno, co v nové podobě lístku přibylo. */
    fun follow(old: String, oldMarks: List<Mark>, new: String, newMarks: List<Mark>) {
        for (m in newMarks) {
            val before = oldMarks.filter { it.seed == m.seed && it.pen == m.pen }
            val from = when {
                before.isEmpty() -> m.start
                old != new || before.any { it.start <= m.start && m.end <= it.end } -> continue
                else -> before.find { it.start == m.start }?.end ?: m.start
            }
            val base = if (m.pen == Pen.Circle) 300f else 160f
            strokes += Move(What.OfMark(m.seed, from), (base + 7f * (m.end - from)).coerceAtMost(500f))
        }
        if (old != new) followLines(old, new)
    }

    /** Porovná jen řádky, které se opravdu změnily. Ostatní se můžou posunout, ale ne kreslit znovu. */
    private fun followLines(old: String, new: String) {
        val (a, b) = old.split('\n') to new.split('\n')
        val shorter = minOf(a.size, b.size)
        var first = 0
        while (first < shorter && a[first] == b[first]) first++
        var last = 0
        while (last < shorter - first && a[a.size - 1 - last] == b[b.size - 1 - last]) last++
        val before = Text.lines(old).subList(first, a.size - last)
        Text.lines(new).subList(first, b.size - last).forEachIndexed { i, line ->
            val was = before.getOrNull(i)?.kind ?: Kind.PLAIN
            if (was == line.kind || line.kind == Kind.PLAIN) return@forEachIndexed
            strokes += if (was.isTask && line.kind.isTask) {
                Move(What.OfTick(line.start), 200f)
            } else {
                Move(What.OfLine(line.start), 260f)
            }
        }
    }

    private fun drawn(what: (What) -> Boolean): Float {
        val t = progress(strokes.findLast { what(it.what) } ?: return 1f)
        return 1 - (1 - t) * (1 - t)
    }

    /** Ke kterému znaku už je tah dokreslený. */
    fun reach(mark: Mark): Float {
        val wanted = { w: What -> w is What.OfMark && w.seed == mark.seed }
        val move = strokes.findLast { wanted(it.what) } ?: return Float.POSITIVE_INFINITY
        val from = (move.what as What.OfMark).from
        return from + (mark.end - from) * drawn(wanted)
    }

    /** Kolik je hotového z podtržení nadpisu nebo z políčka. */
    fun line(line: Line) = drawn { it == What.OfLine(line.start) }

    /** Kolik je vidět z fajfky. Při odškrtnutí zpátky se zase smaže. */
    fun tick(line: Line): Float {
        val t = drawn { it == What.OfTick(line.start) }
        return if (line.kind == Kind.DONE) t else 1 - t
    }
}
