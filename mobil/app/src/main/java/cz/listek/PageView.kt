package cz.listek

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Rect
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.SystemClock
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.Gravity
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import cz.listek.core.Edit
import cz.listek.core.Kind
import cz.listek.core.Line
import cz.listek.core.Mark
import cz.listek.core.Marks
import cz.listek.core.Motion
import cz.listek.core.Pen
import cz.listek.core.Text
import kotlin.math.abs
import kotlin.random.Random

/** Stránka, na kterou se píše. */
@SuppressLint("ViewConstructor", "AppCompatCustomView")
class PageView(context: Context, private val paper: Paper) : EditText(context) {
    private class State(val text: String, val marks: List<Mark>, val cursor: Int)

    val motion = Motion()
    var marks: List<Mark> = emptyList()
        private set

    /** Datum nad první linkou. */
    var date = ""
        set(value) {
            field = value
            invalidate()
        }

    /** Text nebo značky někdo změnil. */
    var onEdit: () -> Unit = {}

    /** Nástroj neměl co označit. */
    var onNothingToMark: () -> Unit = {}

    val content: String get() = shown

    private val style = PageStyle(paper)
    private val undo = ArrayDeque<State>()
    private val redo = ArrayDeque<State>()
    private val clip = Rect()
    private var shown = ""
    private var lines = Text.lines("")
    private var lastEdit = 0L
    private var lastCursor = 0
    private var pressed: Line? = null
    private var pressedAt = 0f to 0f

    /** Nadřazená třída volá naše metody dřív, než jsme celí. */
    private var ready = false

    /** Právě upravujeme text my sami. */
    private var busy = false

    init {
        background = null
        isSaveEnabled = false
        includeFontPadding = false
        gravity = Gravity.TOP or Gravity.START
        paint.set(paper.body)
        typeface = paper.hand
        setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, Paper.BODY * paper.u)
        setTextColor(paper.palette.ink)
        setHintTextColor(Paper.faded(paper.palette.pencil, 0.7f))
        hint = "Napiš si…"
        highlightColor = Paper.faded(paper.palette.selection, 0.75f)
        val natural = paper.metrics.descent - paper.metrics.ascent
        setLineSpacing((paper.lineHeight - natural).toFloat(), 1f)
        setPadding(paper.textLeft, paper.lineHeight, paper.textRight, 4 * paper.lineHeight)
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
            InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
        typeface = paper.hand
        imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN
        setHorizontallyScrolling(false)
        if (Build.VERSION.SDK_INT >= 28) isFallbackLineSpacing = false
        if (Build.VERSION.SDK_INT >= 29) {
            textCursorDrawable = GradientDrawable().apply {
                setColor(paper.palette.ink)
                setSize((2 * paper.u).toInt().coerceAtLeast(2), 0)
            }
        }
        if (Build.VERSION.SDK_INT >= 35) {
            useBoundsForWidth = false
            isLocalePreferredLineHeightForMinimumUsed = false
        }
        addTextChangedListener(Watcher())
        ready = true
    }

    // ------------------------------------------------------------ obsah

    /** Ukáže jiný lístek nebo jinou jeho podobu. */
    fun show(text: String, newMarks: List<Mark>, cursor: Int = text.length) {
        busy = true
        motion.stop()
        setText(text)
        shown = text
        marks = newMarks
        undo.clear()
        redo.clear()
        restyle()
        busy = false
        lastCursor = cursor.coerceIn(0, text.length)
        setSelection(lastCursor)
    }

    private fun restyle() {
        lines = Text.lines(shown)
        style.apply(text, lines)
        invalidate()
    }

    private inner class Watcher : TextWatcher {
        private var start = 0
        private var before = 0
        private var count = 0
        private var cursor = 0

        override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {
            if (!busy) cursor = selectionEnd.coerceAtLeast(0)
        }

        override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {
            if (busy) return
            this.start = start
            this.before = before
            this.count = count
        }

        override fun afterTextChanged(s: Editable) {
            val (old, oldMarks) = shown to marks
            val new = s.toString()
            if (old == new) return
            marks = Marks.followEdit(marks, old, new)
            shown = new
            if (busy) return
            busy = true
            val enter = before == 0 && count == 1 && new[start] == '\n'
            remember(State(old, oldMarks, cursor.coerceAtMost(old.length)), enter)
            if (enter) Text.continueList(old, start)?.let { (wanted, at) -> become(wanted, at) }
            if (before == 1 && count == 0) finishMark(s, old)
            if ('\r' in shown) become(shown.replace("\r\n", "\n").replace('\r', '\n'), null)
            busy = false
            changed(old, oldMarks)
        }

        /** Smazaný kousek skryté značky vezme s sebou i její zbytek. */
        private fun finishMark(s: Editable, old: String) {
            Text.deleteMark(old, start + 1, true)?.let { s.delete(it.from, start) }
                ?: Text.deleteMark(old, start, false)?.let { s.delete(start, it.to - 1) }
        }
    }

    /** Přepíše jen místo, kde se text liší, aby zůstala klávesnice v klidu. */
    private fun become(wanted: String, cursor: Int?) {
        Marks.difference(shown, wanted)?.let { (from, to, end) -> text.replace(from, to, wanted, from, end) }
        if (cursor != null) setSelection(cursor.coerceIn(0, text.length))
    }

    private fun changed(old: String, oldMarks: List<Mark>) {
        motion.follow(old, oldMarks, shown, marks)
        restyle()
        keepCursorVisible()
        onEdit()
    }

    /** Úprava tlačítkem: jeden krok zpátky a klávesnice si musí text načíst znovu. */
    private fun edit(change: () -> Unit) {
        val old = State(shown, marks, selectionEnd.coerceAtLeast(0))
        busy = true
        change()
        busy = false
        if (old.text == shown && old.marks == marks) return
        remember(old, true)
        lastEdit = 0
        changed(old.text, old.marks)
        if (old.text != shown) context.getSystemService(InputMethodManager::class.java).restartInput(this)
    }

    private fun apply(edits: List<Edit>) = edits.forEach { text.replace(it.from, it.to, it.text) }

    fun toggleKind(kind: Kind) = edit {
        val (from, to) = selectionStart.coerceAtLeast(0) to selectionEnd.coerceAtLeast(0)
        apply(Text.toggleKind(shown, minOf(from, to), maxOf(from, to), kind))
        setSelection(selectionEnd.coerceAtLeast(0))
    }

    /** `null` je guma. */
    fun mark(pen: Pen?) {
        val (a, b) = selectionStart.coerceAtLeast(0) to selectionEnd.coerceAtLeast(0)
        var (from, to) = Text.trimRange(shown, minOf(a, b), maxOf(a, b))
        from = Text.visibleCursor(shown, from, false)
        if (from >= to) Text.wordAt(shown, b).let { from = it.first; to = it.second }
        if (from >= to) return onNothingToMark()
        edit {
            marks = if (pen == null) Marks.erase(marks, from, to) else Marks.toggle(marks, from, to, pen, Random.nextInt())
            // Výběr zrušíme, aby bylo vidět, co vzniklo.
            setSelection(to)
        }
    }

    // ------------------------------------------------------------ zpátky a znovu

    private fun remember(state: State, step: Boolean) {
        val now = SystemClock.uptimeMillis()
        if (undo.isEmpty() || step || now - lastEdit > 1000) undo.addLast(state)
        while (undo.size > 200) undo.removeFirst()
        redo.clear()
        lastEdit = now
    }

    fun undo() = travel(undo, redo)
    fun redo() = travel(redo, undo)

    private fun travel(from: ArrayDeque<State>, to: ArrayDeque<State>) {
        val state = from.removeLastOrNull() ?: return
        val old = State(shown, marks, selectionEnd.coerceAtLeast(0))
        to.addLast(old)
        busy = true
        become(state.text, state.cursor)
        marks = state.marks
        busy = false
        lastEdit = 0
        changed(old.text, old.marks)
        context.getSystemService(InputMethodManager::class.java).restartInput(this)
    }

    // ------------------------------------------------------------ kurzor a prsty

    override fun onSelectionChanged(start: Int, end: Int) {
        super.onSelectionChanged(start, end)
        if (!ready || busy || start != end) return
        val from = lastCursor
        lastCursor = start
        val line = lines.find { start in it.start..it.end } ?: return
        val right = Text.visibleCursor(shown, start, start < from && from == line.content)
        if (right != start && right <= length()) setSelection(right)
    }

    /** Červené podtrhávání překlepů by se pletlo s tužkou. Opravy v klávesnici fungují dál. */
    override fun isSuggestionsEnabled() = false

    override fun onTextContextMenuItem(id: Int) =
        super.onTextContextMenuItem(if (id == android.R.id.paste) android.R.id.pasteAsPlainText else id)

    /** Nad kurzorem i pod ním má být vidět ještě jeden řádek. */
    private fun keepCursorVisible() = post {
        val page = layout ?: return@post
        val row = page.getLineForOffset(selectionEnd.coerceIn(0, length()))
        val top = page.getLineTop(row) + totalPaddingTop
        requestRectangleOnScreen(Rect(0, top, width, top + 2 * paper.lineHeight))
    }

    private fun boxAt(x: Float, y: Float): Line? {
        val page = layout ?: return null
        val row = page.getLineForVertical((y - totalPaddingTop).toInt())
        if (y < totalPaddingTop || y > totalPaddingTop + page.height) return null
        val line = lines.find { it.start == page.getLineStart(row) && it.kind.isTask } ?: return null
        return line.takeIf { abs(x - totalPaddingLeft - paper.boxCenter(line)) < 22 * paper.density }
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            pressed = boxAt(event.x, event.y)
            pressedAt = event.x to event.y
        }
        val line = pressed ?: return super.onTouchEvent(event)
        val slop = ViewConfiguration.get(context).scaledTouchSlop
        when (event.actionMasked) {
            MotionEvent.ACTION_MOVE ->
                if (abs(event.x - pressedAt.first) > slop || abs(event.y - pressedAt.second) > slop) pressed = null
            MotionEvent.ACTION_CANCEL -> pressed = null
            MotionEvent.ACTION_UP -> {
                pressed = null
                edit { Text.toggleDone(shown, line.content)?.let { apply(listOf(it)) } }
            }
        }
        return true
    }

    // ------------------------------------------------------------ kreslení

    override fun onDraw(canvas: Canvas) {
        val moving = motion.advance(SystemClock.uptimeMillis())
        canvas.getClipBounds(clip)
        val first = paper.ascent + paper.ruleDrop
        paper.rules(canvas, width.toFloat(), clip.top.toFloat(), clip.bottom.toFloat(), first)
        canvas.drawText(date, paper.textLeft.toFloat(), paper.ascent.toFloat(), paper.small)

        val page = layout
        val (top, bottom) = clip.top - totalPaddingTop - paper.lineHeight to clip.bottom - totalPaddingTop + paper.lineHeight
        if (page != null && shown.isNotEmpty()) canvas.inText { paper.under(it, page, shown, lines, marks, motion, top, bottom) }
        super.onDraw(canvas)
        if (page != null && shown.isNotEmpty()) canvas.inText { paper.over(it, page, shown, lines, marks, motion, top, bottom) }
        if (moving) postInvalidateOnAnimation()
    }

    private inline fun Canvas.inText(draw: (Canvas) -> Unit) {
        save()
        translate(totalPaddingLeft.toFloat(), totalPaddingTop.toFloat())
        draw(this)
        restore()
    }
}
