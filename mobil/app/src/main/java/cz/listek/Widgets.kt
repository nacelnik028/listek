package cz.listek

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView
import cz.listek.core.Kind
import cz.listek.core.Pen
import cz.listek.core.Search
import cz.listek.core.Strokes

/** Nejmenší pohodlná plocha pro prst. */
fun Paper.touch() = (48 * density).toInt()

/** Text tužkou jako tlačítko. Pod prstem se podtrhne. */
@SuppressLint("ViewConstructor", "AppCompatCustomView")
class PenButton(context: Context, private val paper: Paper, label: String, private val act: () -> Unit) : TextView(context) {
    init {
        text = label
        typeface = paper.hand
        setTextSize(TypedValue.COMPLEX_UNIT_PX, 15 * paper.u)
        setTextColor(paper.palette.pencil)
        gravity = Gravity.CENTER
        minHeight = paper.touch()
        minWidth = paper.touch()
        val side = (10 * paper.density).toInt()
        setPadding(side, 0, side, 0)
        isClickable = true
        isFocusable = true
        setOnClickListener { act() }
    }

    override fun getAccessibilityClassName(): CharSequence = "android.widget.Button"

    override fun drawableStateChanged() {
        super.drawableStateChanged()
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        if (isPressed || isFocused) {
            val line = layout ?: return super.onDraw(canvas)
            val left = totalPaddingLeft + line.getLineLeft(0)
            val base = (totalPaddingTop + line.getLineBaseline(0)).toFloat()
            paper.pen(canvas, Pen.Underline, left, left + line.getLineWidth(0), base, Strokes.seedOf(text.toString()))
        }
        super.onDraw(canvas)
    }
}

/** Čím se dá upravit označený text. */
enum class Tool(val label: String, val pen: Pen? = null) {
    TODO("Políčko"), HEADING("Nadpis"),
    YELLOW("Žlutá", Pen.Yellow), PINK("Růžová", Pen.Pink), GREEN("Zelená", Pen.Green), BLUE("Modrá", Pen.Blue),
    UNDERLINE("Podtrhnout", Pen.Underline), CIRCLE("Zakroužkovat", Pen.Circle), STRIKE("Škrtnout", Pen.Strike),
    ERASER("Guma"), UNDO("Zpátky"), REDO("Znovu"),
}

/** Proužek nástrojů nad klávesnicí. */
@SuppressLint("ViewConstructor")
class ToolStrip(context: Context, private val paper: Paper, private val page: PageView) : HorizontalScrollView(context) {
    init {
        setWillNotDraw(false)
        isHorizontalScrollBarEnabled = false
        overScrollMode = OVER_SCROLL_NEVER
        val row = LinearLayout(context)
        for (tool in Tool.entries) row.addView(Swatch(context, tool), paper.touch(), paper.touch())
        addView(row)
    }

    private fun use(tool: Tool) = when (tool) {
        Tool.TODO -> page.toggleKind(Kind.TODO)
        Tool.HEADING -> page.toggleKind(Kind.HEADING)
        Tool.UNDO -> page.undo()
        Tool.REDO -> page.redo()
        else -> page.mark(tool.pen)
    }

    override fun onDraw(canvas: Canvas) {
        canvas.save()
        canvas.translate(scrollX.toFloat(), 0f)
        paper.sheet(canvas, width.toFloat(), height.toFloat())
        paper.rule(canvas, width.toFloat(), 0f)
        canvas.restore()
        super.onDraw(canvas)
    }

    private inner class Swatch(context: Context, private val tool: Tool) : View(context) {
        init {
            contentDescription = tool.label
            tooltipText = tool.label
            isClickable = true
            setOnClickListener { use(tool) }
        }

        override fun getAccessibilityClassName(): CharSequence = "android.widget.Button"

        override fun drawableStateChanged() {
            super.drawableStateChanged()
            invalidate()
        }

        override fun onDraw(canvas: Canvas) {
            val (x, y) = width / 2f to height / 2f
            val p = paper.palette
            if (isPressed) canvas.drawColor(Paper.faded(p.selection, 0.8f))
            val base = y + 5.5f * paper.u
            val pen = tool.pen
            if (pen != null) {
                val stroke = { paper.pen(canvas, pen, x - 9 * paper.u, x + 9 * paper.u, base, Strokes.seedOf(tool.label)) }
                if (pen.layer < 2) stroke()
                letters(canvas, "ab", paper.text(paper.hand, 14.5f, p.ink), x, base)
                if (pen.layer >= 2) stroke()
                return
            }
            when (tool) {
                Tool.TODO -> paper.box(canvas, x - paper.u, y + paper.u, 1f, 1f, p.ink)
                Tool.HEADING -> {
                    letters(canvas, "N", paper.title, x, base)
                    paper.sketch(canvas, x, base, floatArrayOf(-9f, 5.5f, 9f, 4.5f), p.ink)
                }
                Tool.ERASER -> {
                    val body = floatArrayOf(-9f, 3f, 1f, -8f, 9f, -2f, -1f, 9f, -9f, 3f)
                    paper.sketch(canvas, x, y, body, p.ink)
                    paper.sketch(canvas, x, y, floatArrayOf(-4.5f, -2f, 3.5f, 4f), p.ink)
                }
                Tool.UNDO, Tool.REDO -> {
                    val side = if (tool == Tool.UNDO) 1f else -1f
                    val arc = floatArrayOf(-8f, -2f, 0f, -4.5f, 6f, -2f, 8f, 3f, 5.5f, 8f)
                    val tip = floatArrayOf(-3f, -7.5f, -8f, -2f, -2f, 2f)
                    for (line in listOf(arc, tip)) {
                        paper.sketch(canvas, x, y, FloatArray(line.size) { if (it % 2 == 0) line[it] * side else line[it] }, p.pencil)
                    }
                }
                else -> Unit
            }
        }

        private fun letters(canvas: Canvas, text: String, paint: android.text.TextPaint, x: Float, base: Float) =
            canvas.drawText(text, x - paint.measureText(text) / 2, base, paint)
    }
}

/** Jeden lístek v seznamu: název, datum a řádek z něj. Nalezená slova jsou zvýrazněná. */
@SuppressLint("ViewConstructor")
class RowView(context: Context, private val paper: Paper) : View(context) {
    private var hit: Search.Hit? = null
    private var date = ""

    fun show(hit: Search.Hit, date: String) {
        this.hit = hit
        this.date = date
        contentDescription = listOf(hit.title.text, hit.snippet.text, date).filter { it.isNotEmpty() }.joinToString(", ")
        invalidate()
    }

    override fun onMeasure(width: Int, height: Int) = setMeasuredDimension(MeasureSpec.getSize(width), 2 * paper.lineHeight)

    override fun onDraw(canvas: Canvas) {
        val hit = hit ?: return
        if (isPressed) canvas.drawColor(Paper.faded(paper.palette.selection, 0.6f))
        val first = paper.ascent.toFloat()
        val second = first + paper.lineHeight
        paper.rule(canvas, width.toFloat(), first + paper.ruleDrop)
        paper.rule(canvas, width.toFloat(), second + paper.ruleDrop)
        val right = width - paper.textRight.toFloat()
        val dateWidth = paper.small.measureText(date)
        canvas.drawText(date, right - dateWidth, first, paper.small)
        line(canvas, hit.title, paper.title, first, right - dateWidth - 12 * paper.u)
        line(canvas, hit.snippet, snippet, second, right)
    }

    private val snippet = paper.text(paper.hand, 15f, paper.palette.pencil)

    private fun line(canvas: Canvas, line: Search.Line, paint: android.text.TextPaint, base: Float, right: Float) {
        val left = paper.textLeft.toFloat()
        val text = android.text.TextUtils.ellipsize(line.text, paint, right - left, android.text.TextUtils.TruncateAt.END)
        for ((from, to) in line.hits) {
            if (from >= text.length) continue
            val x0 = left + paint.measureText(text, 0, from)
            val x1 = left + paint.measureText(text, 0, minOf(to, text.length))
            paper.pen(canvas, Pen.Yellow, x0, x1, base, from + 1)
        }
        canvas.drawText(text, 0, text.length, left, base, paint)
    }
}
