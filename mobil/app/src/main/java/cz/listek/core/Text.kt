package cz.listek.core

/** Co je řádek zač. V textu to pozná podle značky na začátku, na papíře se místo ní kreslí. */
enum class Kind(val sign: String) {
    PLAIN(""), HEADING("# "), TODO("[ ] "), DONE("[x] ");

    val isTask get() = this == TODO || this == DONE

    fun isLike(other: Kind) = this == other || isTask && other.isTask
}

/** Jeden řádek. Mezi [mark] a [content] je značka, která se na papíře nepíše. */
data class Line(val start: Int, val mark: Int, val content: Int, val end: Int, val kind: Kind)

/** Nahrazení úseku textu jiným. */
data class Edit(val from: Int, val to: Int, val text: String)

/** Totéž co `src/text.rs` v počítači, jen s pozicemi v UTF-16, jak je chce Android. */
object Text {
    fun isSpace(c: Char) = c == ' ' || c in '\t'..'\r' || c == '\u0085' || c == '\u00A0' || c == '\u1680' ||
        c in '\u2000'..'\u200A' || c == '\u2028' || c == '\u2029' || c == '\u202F' || c == '\u205F' || c == '\u3000'

    fun lines(text: CharSequence): List<Line> {
        val out = ArrayList<Line>()
        var start = 0
        while (true) {
            var end = start
            while (end < text.length && text[end] != '\n') end++
            val mark = start + indent(text, start, end)
            val (kind, length) = hiddenMark(text, mark, end)
            out += Line(start, mark, mark + length, end, kind)
            if (end == text.length) return out
            start = end + 1
        }
    }

    private fun lineAt(text: CharSequence, at: Int) = lines(text).find { at in it.start..it.end }

    private fun indent(text: CharSequence, from: Int, to: Int): Int {
        var i = from
        while (i < to && (text[i] == ' ' || text[i] == '\t')) i++
        return i - from
    }

    private fun hiddenMark(text: CharSequence, from: Int, to: Int): Pair<Kind, Int> {
        fun at(i: Int) = if (from + i < to) text[from + i] else '\n'
        var hashes = 0
        while (at(hashes) == '#') hashes++
        if (hashes in 1..3 && at(hashes) == ' ') return Kind.HEADING to hashes + 1
        val b = bullet(text, from, to)
        if (at(b) != '[') return Kind.PLAIN to 0
        return when {
            at(b + 1) == ']' && at(b + 2) == ' ' -> Kind.TODO to b + 3
            at(b + 2) != ']' || at(b + 3) != ' ' -> Kind.PLAIN to 0
            at(b + 1) == ' ' -> Kind.TODO to b + 4
            at(b + 1) == 'x' || at(b + 1) == 'X' -> Kind.DONE to b + 4
            else -> Kind.PLAIN to 0
        }
    }

    private fun bullet(text: CharSequence, from: Int, to: Int) =
        if (from + 1 < to && text[from] in "-*•" && text[from + 1] == ' ') 2 else 0

    private fun trimmed(text: CharSequence, from: Int, to: Int): String {
        val (a, b) = trimRange(text, from, to)
        return text.substring(a, b)
    }

    /** Řádek bez skryté značky a bez mezer na krajích. */
    fun plain(line: String): String {
        val from = line.indexOfFirst { !isSpace(it) }
        if (from < 0) return ""
        return trimmed(line, from + hiddenMark(line, from, line.length).second, line.length)
    }

    fun plainLines(text: String): List<String> = text.split('\n').map(::plain).filter { it.isNotEmpty() }

    /** Prázdný je i lístek, kde zbyly jen značky nadpisů a políček. */
    fun isBlank(text: String) = text.split('\n').all { plain(it).isEmpty() }

    /** Název lístku je jeho první neprázdný řádek. */
    fun title(text: String) = text.split('\n').firstNotNullOfOrNull { l -> plain(l).ifEmpty { null } } ?: ""

    /**
     * Udělá z vybraných řádků [kind]. Když už jím všechny jsou, vrátí je na obyčejné.
     * Úpravy jdou od konce, aby si navzájem neposouvaly místa.
     */
    fun toggleKind(text: CharSequence, from: Int, to: Int, kind: Kind): List<Edit> {
        var chosen = lines(text)
            .filter { it.start <= to && from <= it.end }
            .filter { from == to || it.start < to || it.start == from }
        if (chosen.size > 1) chosen = chosen.filter { it.content < it.end }
        val off = chosen.all { it.kind.isLike(kind) }
        return chosen.asReversed().filter { off || !it.kind.isLike(kind) }.map {
            val bullet = if (it.kind == Kind.PLAIN) bullet(text, it.mark, it.end) else 0
            Edit(it.mark, it.content + bullet, if (off) "" else kind.sign)
        }
    }

    /** Odškrtne úkol na řádku, kde je [at], nebo odškrtnutí zruší. */
    fun toggleDone(text: CharSequence, at: Int): Edit? {
        val line = lineAt(text, at)?.takeIf { it.kind.isTask } ?: return null
        val sign = if (line.kind == Kind.DONE) Kind.TODO.sign else Kind.DONE.sign
        return Edit(line.mark + bullet(text, line.mark, line.end), line.content, sign)
    }

    /**
     * Kurzor nesmí zůstat uvnitř skryté značky. Kdo šel ze začátku řádku doleva ([leaving]),
     * pokračuje na konec předchozího.
     */
    fun visibleCursor(text: CharSequence, at: Int, leaving: Boolean): Int {
        val line = lineAt(text, at) ?: return at
        if (line.kind == Kind.PLAIN || at >= line.content) return at
        return if (leaving && line.start > 0) line.start - 1 else line.content
    }

    /** Mazání na hraně skryté značky ji bere celou, dopředu ([back] = false) i zpátky. */
    fun deleteMark(text: CharSequence, at: Int, back: Boolean): Edit? {
        val all = lines(text)
        val here = all.indexOfFirst { at in it.start..it.end }
        val line = all.getOrNull(here) ?: return null
        if (back) return if (line.kind != Kind.PLAIN && at == line.content) Edit(line.mark, at, "") else null
        val next = all.getOrNull(here + 1) ?: return null
        val joins = at == line.end && line.start < at && next.kind != Kind.PLAIN
        return if (joins) Edit(at, next.content, "") else null
    }

    /**
     * Co udělá Enter uvnitř seznamu: pokračuje odrážkou nebo číslem, na prázdné položce
     * seznam ukončí. `null` je obyčejný nový řádek. Vrací nový text a kurzor.
     */
    fun continueList(text: String, cursor: Int): Pair<String, Int>? {
        val line = lineAt(text, cursor) ?: return null
        if (line.kind == Kind.HEADING) {
            // Před začátkem nadpisu: odsune se dolů celý i se značkou.
            if (cursor != line.content || cursor == line.end) return null
            return text.replaceRange(line.start, line.start, "\n") to cursor + 1
        }
        val (length, next) = listMarker(text, line) ?: return null
        val content = line.mark + length
        if (cursor < content) return null
        if ((content until line.end).all { isSpace(text[it]) }) {
            return text.removeRange(line.start, line.end) to line.start
        }
        val added = "\n" + text.substring(line.start, line.mark) + next
        return text.replaceRange(cursor, cursor, added) to cursor + added.length
    }

    /** Délka značky na začátku položky a značka pro další položku. */
    private fun listMarker(text: String, line: Line): Pair<Int, String>? {
        val bullet = text.substring(line.mark, line.mark + bullet(text, line.mark, line.end))
        if (line.kind.isTask) return line.content - line.mark to bullet + Kind.TODO.sign
        if (bullet.isNotEmpty()) return 2 to bullet
        val item = text.substring(line.mark, line.end)
        val digits = item.takeWhile { it in '0'..'9' }
        val end = item.getOrNull(digits.length)
        if (end != '.' && end != ')' || item.getOrNull(digits.length + 1) != ' ') return null
        // Stejná mez jako v počítači, kde je číslo `u32`.
        val number = digits.toLongOrNull()?.takeIf { it < 0xFFFF_FFFFL } ?: return null
        return digits.length + 2 to "${number + 1}$end "
    }

    /** Uřízne z výběru mezery a konce řádků na krajích. */
    fun trimRange(text: CharSequence, from: Int, to: Int): Pair<Int, Int> {
        var end = to.coerceAtMost(text.length)
        var start = from.coerceAtMost(end)
        while (start < end && isSpace(text[start])) start++
        while (end > start && isSpace(text[end - 1])) end--
        return start to end
    }

    /** Slovo, kterého se kurzor dotýká. Mimo slovo vrací prázdný rozsah. */
    fun wordAt(text: CharSequence, cursor: Int): Pair<Int, Int> {
        var start = cursor.coerceAtMost(text.length)
        var end = start
        while (start > 0) {
            val c = Character.codePointBefore(text, start)
            if (!isWord(c)) break
            start -= Character.charCount(c)
        }
        while (end < text.length) {
            val c = Character.codePointAt(text, end)
            if (!isWord(c)) break
            end += Character.charCount(c)
        }
        return start to end
    }

    private fun isWord(c: Int) = Character.isAlphabetic(c) || when (Character.getType(c).toByte()) {
        Character.DECIMAL_DIGIT_NUMBER, Character.LETTER_NUMBER, Character.OTHER_NUMBER -> true
        else -> false
    }
}
