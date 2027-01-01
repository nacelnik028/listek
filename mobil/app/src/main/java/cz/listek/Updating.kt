package cz.listek

import android.app.ActivityManager
import android.app.Application
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import cz.listek.core.Releases
import cz.listek.core.aboutVersion
import java.io.File
import java.io.IOException
import kotlin.concurrent.thread

/**
 * Hledá nové verze na GitHubu a instaluje je, když aplikace není vidět. Android instalací běžící
 * aplikaci ukončí, takže by jinak zmizela pod rukama.
 */
class Updating(private val app: Application) {
    private val releases = Releases("https://github.com/nacelnik028/listek/releases/download/mobil")
    private val prefs = app.getSharedPreferences("aktualizace", Context.MODE_PRIVATE)
    private val file = File(app.cacheDir, "listek.apk")
    private val main = Handler(Looper.getMainLooper())

    /** Stažená novější verze. */
    private val ready: Int?
        get() = prefs.getInt("stazeno", 0).takeIf { it > BuildConfig.VERSION_CODE && file.exists() }

    /** Android ji bez potvrzení nainstalovat nechce, nebo se to minule nepovedlo. */
    val byHand: Boolean get() = ready != null && prefs.getInt("rucne", 0) == ready

    val about: String get() = aboutVersion(BuildConfig.VERSION_CODE.takeIf { BuildConfig.Z_GITHUBU }, ready, byHand)

    /** Volají se v hlavním vlákně. */
    var onChange: (() -> Unit)? = null
    var onProblem: ((String) -> Unit)? = null

    /** Aplikace se otevřela. */
    fun look() {
        if (!BuildConfig.Z_GITHUBU) return
        UpdateJob.keepComing(app)
        val since = System.currentTimeMillis() - prefs.getLong("kontrola", 0)
        if (since !in 0 until HOUR) thread(name = "aktualizace") { check() }
    }

    /** Aplikace zmizela z obrazovky. */
    fun left() {
        if (ready != null && !byHand) UpdateJob.soon(app)
    }

    @Synchronized
    fun check() {
        try {
            val new = releases.newer(ready ?: BuildConfig.VERSION_CODE)
            if (new != null) {
                releases.download(new, file)
                prefs.edit().putInt("stazeno", new.code).apply()
            }
            prefs.edit().putLong("kontrola", System.currentTimeMillis()).apply()
        } catch (e: IOException) {
            // Bez internetu se nic neděje, zkusí se to příště.
            Log.i(TAG, "Novou verzi teď nejde zjistit: $e")
        }
        main.post { onChange?.invoke() }
    }

    fun installUnseen() {
        if (ready != null && !byHand && !visible()) install()
    }

    @Synchronized
    fun install() {
        if (ready == null) return
        val installer = app.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setAppPackageName(app.packageName)
        if (Build.VERSION.SDK_INT >= 31) {
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        try {
            installer.mySessions.forEach { installer.abandonSession(it.sessionId) }
            val id = installer.createSession(params)
            installer.openSession(id).use { session ->
                session.openWrite("listek", 0, file.length()).use { out ->
                    file.inputStream().use { it.copyTo(out) }
                    session.fsync(out)
                }
                val mutable = if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                val answer = PendingIntent.getBroadcast(
                    app, id, Intent(app, InstallReceiver::class.java), PendingIntent.FLAG_UPDATE_CURRENT or mutable,
                )
                session.commit(answer.intentSender)
            }
        } catch (e: IOException) {
            failed(e.message)
        } catch (e: SecurityException) {
            failed(e.message)
        }
    }

    /** Android chce potvrzení. Okno s ním jde otevřít, jen když je aplikace vidět. */
    fun confirm(question: Intent?) {
        waitForHand()
        if (question != null && visible()) app.startActivity(question.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    fun failed(why: String?) {
        Log.w(TAG, "Instalace se nepovedla: $why")
        waitForHand()
        main.post { onProblem?.invoke("Aktualizace se nepovedla: ${why ?: "neznámá chyba"}") }
    }

    private fun waitForHand() {
        prefs.edit().putInt("rucne", ready ?: 0).apply()
        main.post { onChange?.invoke() }
    }

    private fun visible(): Boolean {
        val now = ActivityManager.RunningAppProcessInfo()
        ActivityManager.getMyMemoryState(now)
        return now.importance <= ActivityManager.RunningAppProcessInfo.IMPORTANCE_VISIBLE
    }

    private companion object {
        const val TAG = "Listek"
        const val HOUR = 60 * 60_000L
    }
}

/** Jak instalace dopadla. Po úspěšné už běží nová verze. */
class InstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val updating = (context.applicationContext as App).updating
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                updating.confirm(intent.getParcelableExtra(Intent.EXTRA_INTENT))
            }
            PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> Unit
            else -> updating.failed(intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE))
        }
    }
}

/** Kontrola na pozadí, a když je co, tak i instalace. */
class UpdateJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        val updating = (application as App).updating
        thread(name = "aktualizace na pozadí") {
            if (params.jobId == REGULAR) updating.check()
            updating.installUnseen()
            jobFinished(params, false)
        }
        return true
    }

    override fun onStopJob(params: JobParameters) = false

    companion object {
        // Čísla 1 a 2 má SyncJob.
        private const val REGULAR = 3
        private const val SOON = 4

        private fun job(context: Context, id: Int) = JobInfo.Builder(id, ComponentName(context, UpdateJob::class.java))

        private fun scheduler(context: Context) = context.getSystemService(JobScheduler::class.java)

        fun keepComing(context: Context) {
            if (scheduler(context).getPendingJob(REGULAR) != null) return
            val regular = job(context, REGULAR).setRequiredNetworkType(JobInfo.NETWORK_TYPE_UNMETERED)
            scheduler(context).schedule(regular.setPeriodic(6 * 60 * 60_000L).setPersisted(true).build())
        }

        /** Chvíli počká, ať se ještě stihnou srovnat lístky a jde se hned vrátit. */
        fun soon(context: Context) {
            scheduler(context).schedule(job(context, SOON).setMinimumLatency(60_000).setOverrideDeadline(10 * 60_000).build())
        }
    }
}
