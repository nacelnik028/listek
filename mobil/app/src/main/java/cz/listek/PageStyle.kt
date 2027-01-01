package cz.listek

import android.graphics.Canvas
import android.graphics.Paint
import android.text.Spannable
import android.text.Spanned
import android.text.TextPaint
import android.text.style.ForegroundColorSpan
import android.text.style.LeadingMarginSpan
import android.text.style.LineHeightSpan
import android.text.style.MetricAffectingSpan
import android.text.style.ReplacementSpan
import android.text.style.UpdateLayout
import cz.listek.core.Kind
import cz.listek.core.Line
import cz.listek.core.Text

/** Sazba lístku: název a nadpisy tučně, místo značek políčka, hotové úkoly zešedlé. */
class PageStyle(private val paper: Paper) {
    /**
     * Podle tohohle poznáme svoje styly mezi cizími. `UpdateLayout` je potřeba, aby se po přidání
     * výšky řádku nebo odsazení znovu přepočítala sazba, sám od sebe to Android nedělá.
     */
    private interface Ours : UpdateLayout

    private class Title(private val paper: Paper) : MetricAffectingSpan(), Ours {
        override fun updateMeasureState(paint: TextPaint) {
            paint.typeface = paper.bold
            paint.textSize = Paper.TITLE * paper.u
        }

        override fun updateDrawState(paint: TextPaint) = updateMeasureState(paint)
    }

    /** Skrytá značka. V textu zůstává, na papíře po ní je jen místo na políčko. */
    private class Gap(val width: Int) : ReplacementSpan(), Ours {
        override fun getSize(paint: Paint, text: CharSequence?, start: Int, end: Int, fm: Paint.FontMetricsInt?) = width
        override fun draw(canvas: Canvas, text: CharSequence?, start: Int, end: Int, x: Float, top: Int, y: Int, bottom: Int, paint: Paint) = Unit
    }

    private class Hang(val rest: Int) : LeadingMarginSpan.Standard(0, rest), Ours
    private class Done(color: Int) : ForegroundColorSpan(color), Ours

    /** Všechny řádky stejně vysoké, ať je v nich nadpis nebo smajlík. */
    private class Steady(private val like: Paint.FontMetricsInt) : LineHeightSpan, Ours {
        override fun chooseHeight(text: CharSequence?, start: Int, end: Int, spanstartv: Int, lineHeight: Int, fm: Paint.FontMetricsInt) {
            fm.ascent = like.ascent
            fm.top = like.ascent
            fm.descent = like.descent
            fm.bottom = like.descent
        }
    }

    private data class Wish(val kind: Class<*>, val from: Int, val to: Int, val size: Int)

    private fun sizeOf(span: Ours) = when (span) {
        is Gap -> span.width
        is Hang -> span.rest
        else -> 0
    }

    private fun make(wish: Wish): Ours = when (wish.kind) {
        Title::class.java -> Title(paper)
        Gap::class.java -> Gap(wish.size)
        Hang::class.java -> Hang(wish.size)
        Done::class.java -> Done(paper.palette.pencil)
        else -> Steady(paper.metrics)
    }

    /** Vymění jen styly, které nesedí, aby se při psaní nepřesazoval celý lístek. */
    fun apply(text: Spannable, lines: List<Line>) {
        val wishes = LinkedHashSet<Wish>()
        if (text.isNotEmpty()) wishes += Wish(Steady::class.java, 0, text.length, 0)
        var titled = false
        for (line in lines) {
            val (from, to) = Text.trimRange(text, line.content, line.end)
            val first = !titled && from < to
            titled = titled || first
            if ((first || line.kind == Kind.HEADING) && line.content < line.end) {
                wishes += Wish(Title::class.java, line.content, line.end, 0)
            }
            if (line.kind == Kind.PLAIN) continue
            val space = if (line.kind.isTask) paper.taskIndent(line) else 0
            wishes += Wish(Gap::class.java, line.start, line.content, space)
            if (space > 0) wishes += Wish(Hang::class.java, line.start, minOf(line.end + 1, text.length), space)
            if (line.kind == Kind.DONE && line.content < line.end) {
                wishes += Wish(Done::class.java, line.content, line.end, 0)
            }
        }
        for (span in text.getSpans(0, text.length, Ours::class.java)) {
            val has = Wish(span.javaClass, text.getSpanStart(span), text.getSpanEnd(span), sizeOf(span))
            if (!wishes.remove(has)) text.removeSpan(span)
        }
        for (wish in wishes) {
            // Výška řádku platí pro celý lístek, tak ať s ním roste a nemusí se při psaní měnit.
            val all = wish.kind == Steady::class.java
            val edges = if (all) Spanned.SPAN_INCLUSIVE_INCLUSIVE else Spanned.SPAN_EXCLUSIVE_EXCLUSIVE
            text.setSpan(make(wish), wish.from, wish.to, edges)
        }
    }
}
