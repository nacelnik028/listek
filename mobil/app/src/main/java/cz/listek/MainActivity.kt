package cz.listek

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Canvas
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.PopupMenu
import android.widget.ScrollView
import android.widget.TextView
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import cz.listek.core.Dates
import cz.listek.core.Search
import cz.listek.core.Text
import cz.listek.core.fingerprint
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId

/** Jediná obrazovka: stránka na psaní, seznam lístků a spojení s počítačem. */
class MainActivity : Activity() {
    private enum class Screen { PAGE, LIST, COMPUTER }

    private val app get() = application as App
    private val notes get() = app.notes
    private val main = Handler(Looper.getMainLooper())

    private lateinit var paper: Paper
    private lateinit var root: FrameLayout
    private lateinit var page: PageView
    private lateinit var scroll: ScrollView
    private lateinit var search: EditText
    private lateinit var empty: TextView
    private lateinit var together: TextView
    private lateinit var computer: LinearLayout
    private lateinit var notice: LinearLayout
    private lateinit var noticeText: TextView
    private lateinit var noticeUndo: View
    private lateinit var noticeInstall: View
    private lateinit var screens: Map<Screen, View>
    private val rows = Rows()

    /** Kudy vede zpátky. Poslední je to, co je vidět. */
    private val path = ArrayDeque(listOf(Screen.PAGE))
    private var id = ""

    /** Otisk podoby, kterou stránka naposledy viděla uloženou. */
    private var seen: String? = null
    private var dirty = false
    private var wantsKeyboard = false
    private var resumed = false
    private var trashed: String? = null
    private val autosave = Runnable { save() }
    private val hideNotice = Runnable { notice.visibility = View.GONE }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        paper = Paper(this)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        setContentView(build())
        app.onNotes = ::refresh
        app.syncing.onState = ::showState
        app.updating.onChange = ::showUpdate
        app.updating.onProblem = { say(it) }
        if (Build.VERSION.SDK_INT >= 33) Back33.install(this)
        if (saved == null) {
            arrive(intent)
        } else {
            val open = saved.getString("id").orEmpty()
            if (notes[open] != null) open(open) else startBlank()
            path.clear()
            saved.getStringArray("path").orEmpty().mapTo(path, Screen::valueOf)
            show(path.last(), 0f)
        }
        showState()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (intent.action == NEW || intent.action == OPEN) arrive(intent)
    }

    private fun arrive(intent: Intent) {
        leave()
        path.clear()
        path += Screen.PAGE
        val wanted = intent.getStringExtra(EXTRA_ID)
        if (intent.action == OPEN && wanted != null && notes[wanted] != null) {
            path.addFirst(Screen.LIST)
            open(wanted)
        } else {
            startBlank()
        }
        show(Screen.PAGE, 0f)
    }

    override fun onResume() {
        super.onResume()
        resumed = true
        page.motion.on = ValueAnimator.areAnimatorsEnabled()
        refresh()
        app.syncing.start()
        app.updating.look()
        showUpdate()
    }

    override fun onPause() {
        resumed = false
        save()
        app.syncing.stop()
        super.onPause()
    }

    override fun onStop() {
        if (!isChangingConfigurations) {
            leave()
            app.updating.left()
        }
        super.onStop()
    }

    override fun onDestroy() {
        if (app.onNotes == ::refresh) app.onNotes = null
        if (app.syncing.onState == ::showState) app.syncing.onState = null
        if (app.updating.onChange == ::showUpdate) {
            app.updating.onChange = null
            app.updating.onProblem = null
        }
        main.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    override fun onSaveInstanceState(out: Bundle) {
        super.onSaveInstanceState(out)
        save()
        out.putString("id", id)
        out.putStringArray("path", path.map { it.name }.toTypedArray())
    }

    override fun onWindowFocusChanged(focused: Boolean) {
        super.onWindowFocusChanged(focused)
        if (focused && wantsKeyboard) showKeyboard()
    }

    // ------------------------------------------------------------ lístek

    private fun startBlank(keyboard: Boolean = true) {
        id = notes.freeId()
        seen = null
        dirty = false
        page.show("", emptyList())
        showDate()
        scroll.scrollTo(0, 0)
        wantsKeyboard = keyboard
        if (keyboard && hasWindowFocus()) showKeyboard()
    }

    private fun open(wanted: String) {
        val note = notes[wanted] ?: return
        id = wanted
        seen = note.hash
        dirty = false
        page.show(note.text, note.marks)
        showDate()
        scroll.scrollTo(0, 0)
        wantsKeyboard = false
        page.clearFocus()
        hideKeyboard()
    }

    private fun showDate() {
        page.date = Dates.page(Dates.created(id) ?: local(notes[id]?.modified ?: System.currentTimeMillis()))
    }

    private fun edited() {
        dirty = true
        main.removeCallbacks(autosave)
        main.postDelayed(autosave, 400)
    }

    private fun save() {
        main.removeCallbacks(autosave)
        if (!dirty || Text.isBlank(page.content)) return
        val at = try {
            notes.save(id, page.content, page.marks, seen)
        } catch (e: java.io.IOException) {
            return say("Nejde uložit: ${e.message}")
        }
        if (at != id) {
            id = at
            showDate()
            sayChanged()
        }
        seen = fingerprint(page.content, page.marks)
        dirty = false
        app.syncing.nudge()
    }

    /** Uloží stránku před odchodem z ní. Všechno smazané ručně je smazaný lístek. */
    private fun leave() {
        if (!Text.isBlank(page.content)) return save()
        dirty = false
        if (notes[id] != null) trash(id)
    }

    private fun trash(what: String) {
        notes.delete(what)
        app.syncing.nudge()
        trashed = what
        say("Smazáno.", noticeUndo)
    }

    private fun bringBack() {
        val back = trashed ?: return
        trashed = null
        notice.visibility = View.GONE
        notes.restore(back)
        app.syncing.nudge()
        if (path.last() == Screen.PAGE) {
            leave()
            open(back)
            slide(scroll, -1f)
        }
    }

    private fun sayChanged() = say("Lístek se mezitím změnil v počítači. Tohle je tvoje verze, ta druhá zůstala vedle.")

    /** Lístky se změnily, třeba přišly z počítače. Rozepsaný text má přednost. */
    private fun refresh() {
        if (path.last() == Screen.LIST) find()
        if (dirty) return save()
        if (Text.isBlank(page.content)) return
        val now = notes[id]
        if (now?.hash == seen) return
        val copy = notes.movedTo(id)
        when {
            copy != null && notes[copy]?.hash == seen -> {
                id = copy
                showDate()
                sayChanged()
            }
            now != null -> {
                seen = now.hash
                page.show(now.text, now.marks, page.selectionEnd.coerceAtLeast(0))
            }
            else -> startBlank(keyboard = false)
        }
    }

    // ------------------------------------------------------------ obrazovky

    private fun go(to: Screen) {
        if (path.last() == to) return
        if (path.last() == Screen.PAGE) leave()
        if (to in path) while (path.last() != to) path.removeLast() else path += to
        show(to, 1f)
    }

    private fun newPage() {
        leave()
        if (path.last() != Screen.PAGE) path += Screen.PAGE
        startBlank()
        show(Screen.PAGE, 1f)
    }

    private fun openFromList(wanted: String) {
        open(wanted)
        if (path.last() != Screen.PAGE) path += Screen.PAGE
        show(Screen.PAGE, 1f)
    }

    private fun deletePage() {
        if (Text.isBlank(page.content) && notes[id] == null) return
        save()
        val gone = id
        if (Screen.LIST in path.dropLast(1)) {
            // Stránka pod seznamem nesmí držet smazaný lístek.
            startBlank(keyboard = false)
            goBack()
        } else {
            startBlank()
            slide(scroll, 1f)
        }
        if (notes[gone] != null) trash(gone)
    }

    /** `false`: není kam, zpátky vede ven z aplikace. */
    private fun goBack(): Boolean {
        if (path.size < 2) return false
        if (path.last() == Screen.PAGE) leave()
        path.removeLast()
        show(path.last(), -1f)
        return true
    }

    private fun show(what: Screen, from: Float) {
        for ((screen, view) in screens) view.visibility = if (screen == what) View.VISIBLE else View.GONE
        if (what != Screen.PAGE) {
            wantsKeyboard = false
            hideKeyboard()
        }
        when (what) {
            Screen.LIST -> {
                if (from > 0) search.setText("")
                find()
            }
            Screen.COMPUTER -> showComputer()
            Screen.PAGE -> if (Text.isBlank(page.content) && hasWindowFocus() && from >= 0) showKeyboard()
        }
        root.invalidate()
        if (from != 0f) slide(screens.getValue(what), from)
        if (Build.VERSION.SDK_INT >= 33) Back33.update(this, path.size > 1)
    }

    /** Nový obsah přijede kousek zespodu nebo shora. */
    private fun slide(view: View, from: Float) {
        if (!ValueAnimator.areAnimatorsEnabled()) return
        view.translationY = from * 18 * paper.density
        view.alpha = 0.15f
        view.animate().translationY(0f).alpha(1f).setDuration(160).start()
    }

    @SuppressLint("GestureBackNavigation")
    @Deprecated("Od Androidu 13 to řeší Back33.")
    override fun onBackPressed() {
        @Suppress("DEPRECATION")
        if (!goBack()) super.onBackPressed()
    }

    private object Back33 {
        private val callbacks = java.util.WeakHashMap<Activity, OnBackInvokedCallback>()

        fun install(activity: MainActivity) {
            if (Build.VERSION.SDK_INT >= 33) callbacks[activity] = OnBackInvokedCallback { activity.goBack() }
        }

        /** Zaregistrovaný, jen když je kam se vracet. Jinak systém ukáže odchod z aplikace. */
        fun update(activity: MainActivity, on: Boolean) {
            val callback = callbacks[activity] ?: return
            if (Build.VERSION.SDK_INT < 33) return
            activity.onBackInvokedDispatcher.unregisterOnBackInvokedCallback(callback)
            if (on) activity.onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback)
        }
    }

    private fun showKeyboard() {
        wantsKeyboard = false
        page.requestFocus()
        page.post { getSystemService(InputMethodManager::class.java).showSoftInput(page, 0) }
    }

    private fun hideKeyboard() {
        getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(window.decorView.windowToken, 0)
    }

    private fun say(text: String, with: View? = null) {
        noticeText.text = text
        for (button in listOf(noticeUndo, noticeInstall)) button.visibility = if (button == with) View.VISIBLE else View.GONE
        notice.visibility = View.VISIBLE
        slide(notice, 0.6f)
        main.removeCallbacks(hideNotice)
        main.postDelayed(hideNotice, 6_000)
    }

    // ------------------------------------------------------------ seznam

    private fun find() {
        rows.hits = Search.search(notes.all(), search.text.toString())
        rows.notifyDataSetChanged()
        empty.visibility = if (rows.hits.isEmpty()) View.VISIBLE else View.GONE
        empty.text = if (search.text.isBlank()) "Zatím tu nic není." else "Nic takového tu není."
    }

    private inner class Rows : BaseAdapter() {
        var hits = listOf<Search.Hit>()

        override fun getCount() = hits.size
        override fun getItem(at: Int) = hits[at]
        override fun getItemId(at: Int) = at.toLong()
        override fun getView(at: Int, old: View?, parent: ViewGroup?): View {
            val row = old as? RowView ?: RowView(this@MainActivity, paper)
            val modified = notes[hits[at].id]?.modified ?: 0
            row.show(hits[at], Dates.short(local(modified), LocalDateTime.now()))
            return row
        }
    }

    private fun offerDelete(row: View, what: String) = PopupMenu(this, row, Gravity.END).run {
        menu.add("Smazat")
        setOnMenuItemClickListener {
            trash(what)
            true
        }
        show()
    }

    // ------------------------------------------------------------ počítač

    private fun showState() {
        together.text = when (app.syncing.state) {
            Syncing.State.ALONE -> "Spojit s počítačem"
            Syncing.State.LOOKING -> "Hledám počítač…"
            Syncing.State.TOGETHER -> "Srovnáno s počítačem"
            Syncing.State.AWAY, Syncing.State.STRANGER -> "Počítač není vidět"
            Syncing.State.NO_WIFI -> "Čeká na Wi-Fi"
        }
        if (path.last() == Screen.COMPUTER) showComputer()
    }

    /** Když to Android bez potvrzení nedovolí, řekne si o něj aplikace po otevření. */
    private fun showUpdate() {
        if (path.last() == Screen.COMPUTER) showComputer()
        if (app.updating.byHand && resumed) say("Je nová verze Lístku.", noticeInstall)
    }

    private fun showComputer() {
        computer.removeAllViews()
        val syncing = app.syncing
        val name = syncing.computer.ifEmpty { "počítač" }
        val last = syncing.last?.let { "Naposledy srovnáno ${Dates.page(it).substringAfter(' ')}." }
        fun write(text: String, strong: Boolean = false) = computer.addView(
            TextView(this).apply {
                this.text = text
                typeface = if (strong) paper.bold else paper.hand
                setTextSize(TypedValue.COMPLEX_UNIT_PX, (if (strong) Paper.TITLE else 15.5f) * paper.u)
                setTextColor(if (strong) paper.palette.ink else paper.palette.pencil)
                setPadding(0, 0, 0, (10 * paper.density).toInt())
            },
        )
        fun button(text: String, act: () -> Unit) {
            val place = LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT)
            place.marginStart = -(10 * paper.density).toInt()
            computer.addView(PenButton(this, paper, text, act), place)
        }
        val scan = { startActivity(Intent(this, ScanActivity::class.java)) }
        write("Lístky i v počítači", strong = true)
        when (syncing.state) {
            Syncing.State.ALONE -> {
                write("V počítači otevři v Lístku Nastavení a klepni na Připojit mobil. Ukáže se kód.")
                write("Lístky putují jen po domácí Wi-Fi, nikam na internet. Psát se dá kdykoli, srovnají se, až budete oba doma.")
                button("Namířit na kód", scan)
            }
            Syncing.State.TOGETHER -> write("Spojeno: $name. Změny se srovnávají samy.")
            Syncing.State.LOOKING -> write("Hledám $name v domácí síti…")
            Syncing.State.AWAY -> write("$name teď není vidět. Musí být zapnutý, na stejné síti a běžet na něm Lístek.")
            Syncing.State.NO_WIFI -> write("Mobil není na Wi-Fi. Lístky se srovnají, až bude doma.")
            Syncing.State.STRANGER -> write("Počítač má nový kód. Namiř na něj znovu, lístky v mobilu zůstanou.")
        }
        if (last != null && syncing.state != Syncing.State.TOGETHER) write(last)
        if (syncing.state != Syncing.State.ALONE) {
            button("Namířit na nový kód", scan)
            button("Odpojit od počítače") { syncing.unpair() }
        }
        write(app.updating.about)
        if (app.updating.byHand) button("Nainstalovat", app.updating::install)
    }

    // ------------------------------------------------------------ stavba

    private fun build(): View {
        page = PageView(this, paper).apply {
            onEdit = ::edited
            onNothingToMark = { say("Označ text, nebo polož kurzor na slovo.") }
        }
        scroll = ScrollView(this).apply {
            isFillViewport = true
            addView(page, MATCH_PARENT, WRAP_CONTENT)
        }
        notice = notice()
        screens = mapOf(Screen.PAGE to pageScreen(), Screen.LIST to listScreen(), Screen.COMPUTER to computerScreen())
        root = Sheet(this)
        for (view in screens.values) root.addView(view, MATCH_PARENT, MATCH_PARENT)
        val above = FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM)
        above.bottomMargin = paper.touch()
        root.addView(notice, above)
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val types = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime() or WindowInsetsCompat.Type.displayCutout()
            val edge = insets.getInsets(types)
            view.setPadding(edge.left, edge.top, edge.right, edge.bottom)
            WindowInsetsCompat.CONSUMED
        }
        return root
    }

    private fun column() = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

    private fun bar(vararg parts: View?) = LinearLayout(this).apply {
        setPadding(paper.textLeft - (10 * paper.density).toInt(), 0, (6 * paper.density).toInt(), 0)
        for (part in parts) {
            if (part == null) addView(View(context), LinearLayout.LayoutParams(0, 1, 1f)) else addView(part, WRAP_CONTENT, paper.touch())
        }
    }

    private fun button(text: String, act: () -> Unit) = PenButton(this, paper, text, act)

    private fun pageScreen() = column().apply {
        addView(bar(button("Všechny lístky") { go(Screen.LIST) }, null, button("Smazat", ::deletePage), button("Nový", ::newPage)))
        addView(scroll, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        addView(ToolStrip(context, paper, page), MATCH_PARENT, paper.touch())
    }

    private fun listScreen() = column().apply {
        search = EditText(context).apply {
            background = null
            hint = "Hledat"
            typeface = paper.hand
            includeFontPadding = false
            setSingleLine()
            setTextSize(TypedValue.COMPLEX_UNIT_PX, Paper.BODY * paper.u)
            setTextColor(paper.palette.ink)
            setHintTextColor(paper.palette.pencil)
            highlightColor = paper.palette.selection
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            typeface = paper.hand
            imeOptions = EditorInfo.IME_ACTION_SEARCH or EditorInfo.IME_FLAG_NO_EXTRACT_UI
            setPadding(paper.textLeft, 0, paper.textRight, 0)
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
                override fun afterTextChanged(s: Editable?) = find()
            })
        }
        empty = TextView(context).apply {
            typeface = paper.hand
            setTextSize(TypedValue.COMPLEX_UNIT_PX, Paper.BODY * paper.u)
            setTextColor(paper.palette.pencil)
            setPadding(paper.textLeft, paper.lineHeight, paper.textRight, 0)
        }
        val list = ListView(context).apply {
            adapter = rows
            divider = null
            selector = android.graphics.drawable.ColorDrawable(0)
            overScrollMode = View.OVER_SCROLL_NEVER
            setOnItemClickListener { _, _, at, _ -> openFromList(rows.hits[at].id) }
            setOnItemLongClickListener { _, row, at, _ ->
                offerDelete(row, rows.hits[at].id)
                true
            }
        }
        val middle = FrameLayout(context).apply {
            addView(list, MATCH_PARENT, MATCH_PARENT)
            addView(empty, MATCH_PARENT, WRAP_CONTENT)
        }
        together = button("Spojit s počítačem") { go(Screen.COMPUTER) }
        addView(search, MATCH_PARENT, paper.touch())
        addView(middle, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        addView(bar(together, null, button("Nový lístek", ::newPage)))
    }

    private fun computerScreen() = column().apply {
        computer = column().apply { setPadding(paper.textLeft, paper.lineHeight / 2, paper.textRight, paper.lineHeight) }
        addView(bar(button("Všechny lístky") { goBack() }))
        addView(ScrollView(context).apply { addView(computer) }, MATCH_PARENT, MATCH_PARENT)
    }

    private fun notice() = LinearLayout(this).apply {
        gravity = Gravity.CENTER_VERTICAL
        visibility = View.GONE
        setBackgroundColor(paper.palette.selection)
        isClickable = true
        noticeText = TextView(context).apply {
            typeface = paper.hand
            setTextSize(TypedValue.COMPLEX_UNIT_PX, 14.5f * paper.u)
            setTextColor(paper.palette.ink)
            val space = (10 * paper.density).toInt()
            setPadding(paper.textLeft, space, space, space)
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        noticeUndo = button("Vrátit", ::bringBack).apply { setTextColor(paper.palette.ink) }
        addView(noticeText, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        noticeInstall = button("Nainstalovat") { app.updating.install() }.apply { setTextColor(paper.palette.ink) }
        addView(noticeUndo)
        addView(noticeInstall)
    }

    /** List papíru pod vším ostatním. */
    @SuppressLint("ViewConstructor")
    private inner class Sheet(context: Context) : FrameLayout(context) {
        init {
            setWillNotDraw(false)
        }

        override fun onDraw(canvas: Canvas) {
            paper.sheet(canvas, width.toFloat(), height.toFloat())
            canvas.save()
            canvas.translate(paddingLeft.toFloat(), 0f)
            val strip = if (path.last() == Screen.PAGE) paddingBottom + paper.touch() else 0
            paper.marginLine(canvas, (height - strip).toFloat())
            canvas.restore()
        }
    }

    companion object {
        const val NEW = "cz.listek.NOVY"
        const val OPEN = "cz.listek.OTEVRIT"
        const val EXTRA_ID = "id"

        private fun local(millis: Long) = LocalDateTime.ofInstant(Instant.ofEpochMilli(millis), ZoneId.systemDefault())

        fun intent(context: Context, action: String, id: String? = null): Intent =
            Intent(context, MainActivity::class.java).setAction(action).putExtra(EXTRA_ID, id)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
    }
}
