package cz.listek

import cz.listek.core.Dates
import cz.listek.core.Edit
import cz.listek.core.Kind
import cz.listek.core.Mark
import cz.listek.core.Marks
import cz.listek.core.Note
import cz.listek.core.Pen
import cz.listek.core.Search
import cz.listek.core.Strokes
import cz.listek.core.Text
import cz.listek.core.fingerprint
import cz.listek.core.marksFromWire
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.LocalDateTime

/** Vzory spočítal Lístek v počítači (`tests/core/phone.rs`). Pozice v nich jsou ve znacích. */
class SamplesTest {
    private val samples = JSONObject(javaClass.getResource("/vzory.json")!!.readText())

    private fun JSONArray.objects() = (0 until length()).map(::getJSONObject)
    private fun JSONArray.ints() = (0 until length()).map(::getInt)
    private fun JSONObject.text(key: String): String? = if (isNull(key)) null else getString(key)

    private fun apply(text: String, edits: List<Edit>) =
        edits.fold(text) { t, e -> t.replaceRange(e.from, e.to, e.text) }

    @Test
    fun textIsReadAndEditedTheSame() {
        for (sample in samples.getJSONArray("texts").objects()) {
            val text = sample.getString("text")
            val at = { chars: Int -> text.offsetByCodePoints(0, chars) }
            assertEquals(text, sample.getString("title"), Text.title(text))
            assertEquals(text, sample.getBoolean("blank"), Text.isBlank(text))
            val lines = sample.getJSONArray("lines")
            val wanted = (0 until lines.length()).map(lines::getJSONArray).map { l ->
                (0..3).map { at(l.getInt(it)) } to l.getString(4).uppercase()
            }
            assertEquals(text, wanted, Text.lines(text).map { listOf(it.start, it.mark, it.content, it.end) to it.kind.name })

            sample.getJSONArray("at").objects().forEachIndexed { i, s ->
                val here = at(i)
                val name = "${text.take(here)}|${text.drop(here)}"
                assertEquals(name, s.text("done"), Text.toggleDone(text, here)?.let { apply(text, listOf(it)) })
                assertEquals(name, at(s.getInt("stay")), Text.visibleCursor(text, here, false))
                assertEquals(name, at(s.getInt("leave")), Text.visibleCursor(text, here, true))
                assertEquals(name, s.text("back"), Text.deleteMark(text, here, true)?.let { apply(text, listOf(it)) })
                assertEquals(name, s.text("forward"), Text.deleteMark(text, here, false)?.let { apply(text, listOf(it)) })
                val enter = s.optJSONArray("enter")?.let { it.getString(0) to it.getInt(1) }
                val got = Text.continueList(text, here)?.let { (t, c) -> t to t.codePointCount(0, c) }
                assertEquals(name, enter, got)
                val word = Text.wordAt(text, here)
                assertEquals(name, s.getJSONArray("word").ints().map(at), listOf(word.first, word.second))
            }
            for (s in sample.getJSONArray("pick").objects()) {
                val (from, to) = s.getJSONArray("range").ints().map(at)
                val name = "$text [$from, $to]"
                assertEquals(name, s.getString("heading"), apply(text, Text.toggleKind(text, from, to, Kind.HEADING)))
                assertEquals(name, s.getString("todo"), apply(text, Text.toggleKind(text, from, to, Kind.TODO)))
                val trimmed = Text.trimRange(text, from, to)
                assertEquals(name, s.getJSONArray("trim").ints().map(at), listOf(trimmed.first, trimmed.second))
            }
        }
    }

    @Test
    fun marksFollowTheSameRules() {
        val sample = samples.getJSONObject("marks")
        var text = sample.getString("text")
        var marks = listOf<Mark>()
        sample.getJSONArray("steps").objects().forEachIndexed { i, step ->
            val what = step.getJSONObject("do")
            val at = { key: String -> text.offsetByCodePoints(0, what.getInt(key)) }
            when (what.getString("op")) {
                "erase" -> marks = Marks.erase(marks, at("from"), at("to"))
                "toggle" -> marks = Marks.toggle(
                    marks, at("from"), at("to"), Pen.valueOf(what.getString("pen")), what.getLong("seed").toInt(),
                )
                else -> {
                    val new = what.getString("text")
                    marks = Marks.followEdit(marks, text, new)
                    text = new
                }
            }
            assertEquals("krok $i: $what", marksFromWire(text, step.getJSONArray("marks")), marks)
            assertEquals("krok $i: $what", step.getString("hash"), fingerprint(text, marks))
        }
    }

    @Test
    fun strokesHaveTheSameShape() {
        for (s in samples.getJSONArray("shapes").objects()) {
            val (x0, x1) = listOf("x0", "x1").map { s.getDouble(it).toFloat() }
            val seed = s.getLong("seed").toInt()
            val close = { name: String, got: FloatArray ->
                val wanted = s.getJSONArray(name)
                assertEquals("$name $s", wanted.length(), got.size)
                got.forEachIndexed { i, v -> assertEquals("$name[$i] $seed", wanted.getDouble(i), v.toDouble(), 0.02) }
            }
            close("stroke", Strokes.stroke(x0, x1, 100f, s.getDouble("height").toFloat(), seed))
            close("circle", Strokes.circle(x0, x1, 100f, seed))
        }
    }

    @Test
    fun searchFindsTheSame() {
        val sample = samples.getJSONObject("search")
        val notes = sample.getJSONArray("notes").objects()
            .map { Note(it.getString("id"), it.getString("text"), emptyList(), 0, null, false) }
        for (s in sample.getJSONArray("found").objects()) {
            val query = s.getString("query")
            val line = { l: Search.Line -> l.text to l.hits.map { (a, b) -> listOf(a, b).map { l.text.codePointCount(0, it) } } }
            val wantedLine = { l: JSONObject ->
                val hits = l.getJSONArray("hits")
                l.getString("text") to (0 until hits.length()).map { hits.getJSONArray(it).ints() }
            }
            val wanted = s.getJSONArray("hits").objects()
                .map { Triple(it.getString("id"), wantedLine(it.getJSONObject("title")), wantedLine(it.getJSONObject("snippet"))) }
            assertEquals(query, wanted, Search.search(notes, query).map { Triple(it.id, line(it.title), line(it.snippet)) })
        }
    }

    @Test
    fun datesReadTheSame() {
        for (s in samples.getJSONArray("dates").objects()) {
            val (at, now) = listOf("at", "now").map { LocalDateTime.parse(s.getString(it).replace(' ', 'T')) }
            assertEquals(s.getString("page"), Dates.page(at))
            assertEquals(s.getString("short"), Dates.short(at, now))
        }
    }
}
