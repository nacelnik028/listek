package cz.listek

import android.app.Application
import android.os.Handler
import android.os.Looper
import cz.listek.core.Notes
import java.io.File

class App : Application() {
    lateinit var notes: Notes
        private set
    lateinit var syncing: Syncing
        private set
    lateinit var updating: Updating
        private set

    /** Otevřená obrazovka chce vědět o změnách. Volá se v hlavním vlákně. */
    var onNotes: (() -> Unit)? = null

    private val main = Handler(Looper.getMainLooper())
    private val redrawWidgets = Runnable { PaperWidget.update(this) }

    override fun onCreate() {
        super.onCreate()
        notes = Notes(File(filesDir, "listky"))
        syncing = Syncing(this, notes)
        updating = Updating(this)
        notes.onChange = {
            main.post { onNotes?.invoke() }
            main.removeCallbacks(redrawWidgets)
            main.postDelayed(redrawWidgets, 600)
        }
    }
}
