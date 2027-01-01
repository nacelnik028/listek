package cz.listek

import android.content.Context
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import android.graphics.Typeface
import android.text.Layout
import android.text.TextPaint
import android.util.TypedValue
import cz.listek.core.Kind
import cz.listek.core.Line
import cz.listek.core.Mark
import cz.listek.core.Motion
import cz.listek.core.Pen
import cz.listek.core.Rng
import cz.listek.core.Strokes
import cz.listek.core.Text
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/** Barvy stejné jako v počítači. */
class Palette(
    val paper: Int, val line: Int, val margin: Int, val ink: Int, val pencil: Int, val selection: Int, val red: Int,
    private val yellow: Int, private val pink: Int, private val green: Int, private val blue: Int,
) {
    fun pen(pen: Pen) = when (pen) {
        Pen.Yellow -> yellow
        Pen.Pink -> pink
        Pen.Green -> green
        Pen.Blue -> blue
        Pen.Underline, Pen.Circle -> red
        Pen.Strike -> ink
    }

    companion object {
        private fun c(rgb: Int) = rgb or (0xFF shl 24)
        val DAY = Palette(
            c(0xFAF9F3), c(0xCBDBEA), c(0xE8A3A8), c(0x1F2C5C), c(0x666B7C), c(0xCFDDF3), c(0xCB2F45),
            c(0xFFE34D), c(0xFFAFCC), c(0xB2EB8E), c(0xA0DAFA),
        )
        val NIGHT = Palette(
            c(0x26282F), c(0x383E4C), c(0x74454B), c(0xEEEADD), c(0xA3A6B2), c(0x3F4E6E), c(0xF27B8A),
            c(0x80690C), c(0x863558), c(0x38692E), c(0x215C80),
        )
    }
}

fun isNight(context: Context) =
    context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

/**
 * Papír, inkoust a tahy od ruky. Všechny rozměry jsou v bodech [u], ve kterých je
 * popsaný i Lístek v počítači, a rostou s velikostí písma nastavenou v mobilu.
 */
class Paper(context: Context, val night: Boolean = isNight(context)) {
    val palette = if (night) Palette.NIGHT else Palette.DAY
    val u = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, BODY, context.resources.displayMetrics) / BODY
    val density = context.resources.displayMetrics.density
    val hand: Typeface = context.resources.getFont(R.font.pismo)
    val bold: Typeface = context.resources.getFont(R.font.pismo_tucne)

    val lineHeight = (LINE * u).roundToInt()
    val textLeft = (TEXT_LEFT * u).roundToInt()
    val textRight = (16 * u).roundToInt()

    val body = text(hand, BODY, palette.ink)
    val title = text(bold, TITLE, palette.ink)
    val small = text(hand, SMALL, palette.pencil)

    /** Výška běžného řádku bez mezery mezi linkami. Podle ní se srovnají i nadpisy a smajlíci. */
    val metrics: Paint.FontMetricsInt = body.fontMetricsInt
    val ascent get() = -metrics.ascent

    /** O kolik je linka pod účařím. */
    val ruleDrop = 3.5f * u

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val pencil = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeJoin = Paint.Join.ROUND
        strokeCap = Paint.Cap.ROUND
    }
    private val grain by lazy { Paint().apply { shader = grainShader() } }
    private val shapes = HashMap<Any, List<Path>>()

    fun text(face: Typeface, size: Float, color: Int) = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
        typeface = face
        textSize = size * u
        this.color = color
    }

    // ------------------------------------------------------------ papír

    /** Jemné zrno papíru, stejný vzorek jako v počítači. */
    private fun grainShader(): Shader {
        val rng = Rng(20_270_101)
        val shade = FloatArray(GRAIN * GRAIN) { rng.range(-2.2f, 2.2f) }
        repeat(260) {
            var (x, y) = rng.range(0f, GRAIN.toFloat()) to rng.range(0f, GRAIN.toFloat())
            var angle = rng.range(0f, (2 * PI).toFloat())
            val depth = rng.range(-5f, 2.5f)
            repeat(rng.range(6f, 26f).toInt()) {
                val wrap = { v: Float -> v.mod(GRAIN.toFloat()).toInt().coerceAtMost(GRAIN - 1) }
                shade[wrap(y) * GRAIN + wrap(x)] += depth
                angle += rng.range(-0.25f, 0.25f)
                x += cos(angle)
                y += sin(angle)
            }
        }
        val strength = if (night) 0.8f else 1f
        val p = palette.paper
        val pixels = IntArray(shade.size) { i ->
            val tone = { c: Int -> (c + shade[i] * strength).roundToInt().coerceIn(0, 255) }
            Color.rgb(tone(Color.red(p)), tone(Color.green(p)), tone(Color.blue(p)))
        }
        val bitmap = Bitmap.createBitmap(pixels, GRAIN, GRAIN, Bitmap.Config.ARGB_8888)
        return BitmapShader(bitmap, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT).apply {
            val size = (density / 1.5f).roundToInt().coerceAtLeast(1).toFloat()
            setLocalMatrix(Matrix().apply { setScale(size, size) })
        }
    }

    fun sheet(canvas: Canvas, width: Float, height: Float) = canvas.drawRect(0f, 0f, width, height, grain)

    fun marginLine(canvas: Canvas, height: Float) {
        fill.color = palette.margin
        val x = (MARGIN * u).roundToInt().toFloat()
        canvas.drawRect(x, 0f, x + density.coerceAtLeast(1f), height, fill)
    }

    /** Linky sešitu mezi [top] a [bottom], [first] je první z nich. */
    fun rules(canvas: Canvas, width: Float, top: Float, bottom: Float, first: Float) {
        var n = ((top - first) / lineHeight).toInt().coerceAtLeast(0)
        while (first + n * lineHeight < bottom) rule(canvas, width, first + n++ * lineHeight)
    }

    fun rule(canvas: Canvas, width: Float, y: Float) {
        fill.color = palette.line
        val top = y.roundToInt().toFloat()
        canvas.drawRect(0f, top, width, top + (density / 2).roundToInt().coerceAtLeast(1), fill)
    }

    // ------------------------------------------------------------ tahy

    /** Hotové tvary si pamatuje, kreslí se v každém snímku znovu. */
    private fun cached(key: Any, make: () -> List<Path>): List<Path> {
        if (shapes.size > 400) shapes.clear()
        return shapes.getOrPut(key, make)
    }

    private fun ribbon(columns: FloatArray): Path {
        val path = Path()
        val last = columns.size / 4 - 1
        if (last < 1) return path
        path.moveTo(columns[0] * u, columns[1] * u)
        for (i in 1..last) path.lineTo(columns[4 * i] * u, columns[4 * i + 1] * u)
        for (i in last downTo 0) path.lineTo(columns[4 * i + 2] * u, columns[4 * i + 3] * u)
        path.close()
        return path
    }

    private fun polyline(points: FloatArray): Path {
        val path = Path()
        if (points.size < 4) return path
        path.moveTo(points[0] * u, points[1] * u)
        for (i in 1 until points.size / 2) path.lineTo(points[2 * i] * u, points[2 * i + 1] * u)
        return path
    }

    /** Tah perem přes vodorovný úsek textu stojícího na [baseline]. Nakreslí z něj díl [drawn]. */
    fun pen(canvas: Canvas, pen: Pen, x0: Float, x1: Float, baseline: Float, seed: Int, drawn: Float = 1f) {
        if (drawn <= 0f) return
        val width = (x1 - x0) / u
        val make = {
            fun stroke(center: Float, height: Float) = Strokes.trace(Strokes.stroke(0f, width, center, height, seed), drawn)
            when (pen) {
                Pen.Circle -> listOf(polyline(Strokes.traceLine(Strokes.circle(0f, width, -5.5f, seed), drawn)))
                Pen.Underline -> listOf(ribbon(stroke(4.5f, 1.9f)))
                Pen.Strike -> listOf(ribbon(stroke(-5f, 1.7f)))
                else -> stroke(-5.5f, 21f).let { listOf(ribbon(it), ribbon(streak(it, seed))) }
            }
        }
        val paths = if (drawn >= 1f) cached(listOf(pen, seed, width), make) else make()
        val color = palette.pen(pen)
        canvas.save()
        canvas.translate(x0, baseline)
        if (pen == Pen.Circle) {
            pencil.color = color
            pencil.strokeWidth = 1.7f * u
            canvas.drawPath(paths[0], pencil)
        } else if (paths.size == 1) {
            fill.color = color
            canvas.drawPath(paths[0], fill)
        } else {
            fill.color = faded(color, 0.88f)
            canvas.drawPath(paths[0], fill)
            val (r, g, b) = Triple(Color.red(color) * 0.93f, Color.green(color) * 0.9f, Color.blue(color) * 0.88f)
            fill.color = faded(Color.rgb(r.toInt(), g.toInt(), b.toInt()), 0.5f)
            canvas.drawPath(paths[1], fill)
        }
        canvas.restore()
    }

    /** Druhý, užší průchod: fix nikdy nepustí barvu všude stejně. */
    private fun streak(columns: FloatArray, seed: Int): FloatArray {
        val rng = Rng(seed xor 0x5bd1e995)
        val (from, to) = rng.range(0.5f, 0.62f) to rng.range(0.86f, 0.96f)
        return FloatArray(columns.size) { i ->
            val column = i / 4 * 4
            val (a, b) = columns[column + i % 2] to columns[column + 2 + i % 2]
            a + (b - a) * if (i % 4 < 2) from else to
        }
    }

    private fun headingLine(canvas: Canvas, x0: Float, x1: Float, baseline: Float, seed: Int, drawn: Float) {
        if (drawn <= 0f) return
        val width = (x1 - x0) / u
        val make = { listOf(ribbon(Strokes.trace(Strokes.stroke(0f, width, 6.5f, 1.8f, seed), drawn))) }
        val path = if (drawn >= 1f) cached(listOf("nadpis", seed, width), make) else make()
        fill.color = faded(palette.ink, 0.85f)
        canvas.save()
        canvas.translate(x0, baseline)
        canvas.drawPath(path[0], fill)
        canvas.restore()
    }

    /** Políčko od ruky. [frame] a [tick] říkají, kolik je z něj a z fajfky nakreslené. */
    fun box(canvas: Canvas, x: Float, y: Float, frame: Float, tick: Float, color: Int = palette.pencil) {
        canvas.save()
        canvas.translate(x, y)
        pencil.color = color
        pencil.strokeWidth = 1.4f * u
        canvas.drawPath(polyline(Strokes.traceLine(BOX, frame)), pencil)
        pencil.color = palette.red
        pencil.strokeWidth = 2.5f * u
        canvas.drawPath(polyline(Strokes.traceLine(TICK, tick)), pencil)
        canvas.restore()
    }

    /** Čára tužkou z dvojic x, y v bodech. */
    fun sketch(canvas: Canvas, x: Float, y: Float, points: FloatArray, color: Int, width: Float = 1.6f) {
        canvas.save()
        canvas.translate(x, y)
        pencil.color = color
        pencil.strokeWidth = width * u
        canvas.drawPath(polyline(points), pencil)
        canvas.restore()
    }

    // ------------------------------------------------------------ lístek

    /** Místo, které má úkol vlevo na políčko. */
    fun taskIndent(line: Line) = ((BOX_SPACE + (line.mark - line.start) * 7) * u).roundToInt()

    fun boxCenter(line: Line) = ((line.mark - line.start) * 7 + 9) * u

    /** Všechno, co je pod písmem: fixy a podtržení. Začátek plátna je začátek sazby. */
    fun under(canvas: Canvas, page: Layout, text: CharSequence, lines: List<Line>, marks: List<Mark>, motion: Motion?, top: Int, bottom: Int) {
        strokes(canvas, page, text, lines, marks.filter { it.pen.layer < 2 }, motion, top, bottom)
        eachRow(page, lines, top, bottom) { row, line, nth ->
            val from = maxOf(line.content, page.getLineStart(row))
            val to = visibleEnd(page, text, row, from)
            if (line.kind == Kind.HEADING && from < to) {
                val (x0, x1) = x(page, row, from) to x(page, row, to)
                headingLine(canvas, x0, x1, page.getLineBaseline(row).toFloat(), 41 + nth, motion?.line(line) ?: 1f)
            }
        }
    }

    /** Všechno, co je přes písmo: škrtání, kroužky a políčka. */
    fun over(canvas: Canvas, page: Layout, text: CharSequence, lines: List<Line>, marks: List<Mark>, motion: Motion?, top: Int, bottom: Int) {
        eachRow(page, lines, top, bottom) { row, line, _ ->
            if (line.kind.isTask && page.getLineStart(row) == line.start) {
                val y = page.getLineBaseline(row) - 6f * u
                val tick = motion?.tick(line) ?: if (line.kind == Kind.DONE) 1f else 0f
                box(canvas, boxCenter(line), y, motion?.line(line) ?: 1f, tick)
            }
        }
        strokes(canvas, page, text, lines, marks.filter { it.pen.layer >= 2 }, motion, top, bottom)
    }

    /** Projde viditelné řádky sazby. `nth` je pořadí mezi nadpisy a úkoly. */
    private fun eachRow(page: Layout, lines: List<Line>, top: Int, bottom: Int, each: (Int, Line, Int) -> Unit) {
        val special = lines.filter { it.kind != Kind.PLAIN }
        if (special.isEmpty()) return
        for (row in page.getLineForVertical(top)..page.getLineForVertical(bottom)) {
            val start = page.getLineStart(row)
            val nth = special.indexOfFirst { start in it.start..it.end }
            if (nth >= 0) each(row, special[nth], nth)
        }
    }

    private fun strokes(canvas: Canvas, page: Layout, text: CharSequence, lines: List<Line>, marks: List<Mark>, motion: Motion?, top: Int, bottom: Int) {
        if (marks.isEmpty()) return
        for (row in page.getLineForVertical(top)..page.getLineForVertical(bottom)) {
            val start = page.getLineStart(row)
            val end = page.getLineEnd(row)
            for (m in marks) {
                if (m.start >= end || start >= m.end) continue
                var from = maxOf(m.start, start)
                lines.find { from in it.start..it.end }?.let { if (it.kind != Kind.PLAIN) from = maxOf(from, it.content) }
                val to = minOf(m.end, visibleEnd(page, text, row, from, m.end))
                if (from >= to) continue
                // Přes víc řádků se kreslí postupně, jeden po druhém.
                val drawn = (((motion?.reach(m) ?: Float.POSITIVE_INFINITY) - from) / (to - from)).coerceAtMost(1f)
                pen(canvas, m.pen, x(page, row, from), x(page, row, to), page.getLineBaseline(row).toFloat(), m.seed + row * 0x9E37, drawn)
            }
        }
    }

    private fun visibleEnd(page: Layout, text: CharSequence, row: Int, from: Int, limit: Int = Int.MAX_VALUE): Int {
        var end = minOf(page.getLineEnd(row), limit, text.length)
        while (end > from && Text.isSpace(text[end - 1])) end--
        return end
    }

    /** Konec řádku by sazba hlásila až na začátku dalšího. */
    private fun x(page: Layout, row: Int, at: Int) =
        if (at >= page.getLineEnd(row)) page.getLineRight(row) else page.getPrimaryHorizontal(at)

    companion object {
        const val BODY = 16.5f
        const val TITLE = 20f
        const val SMALL = 13.5f
        const val LINE = 32f
        const val MARGIN = 26f
        const val TEXT_LEFT = 38f
        private const val BOX_SPACE = 27
        private const val GRAIN = 256
        private val BOX = floatArrayOf(-6.5f, -6f, 6f, -7f, 6.8f, 6.2f, -6f, 6.8f, -6.5f, -6f)
        private val TICK = floatArrayOf(-4f, -0.5f, -0.8f, 4f, 8.5f, -9f)

        fun faded(color: Int, alpha: Float) = Color.argb((alpha * 255).roundToInt(), Color.red(color), Color.green(color), Color.blue(color))
    }
}
