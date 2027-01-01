package cz.listek

import android.app.Application
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.Handler
import android.os.Looper
import cz.listek.core.Link
import cz.listek.core.Notes
import cz.listek.core.Pairing
import cz.listek.core.Sync
import java.io.IOException
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface
import java.security.cert.CertificateException
import java.time.LocalDateTime
import kotlin.concurrent.thread

/** Drží spojení s počítačem, dokud je aplikace vidět, a občas se ozve i na pozadí. */
class Syncing(private val app: Application, private val notes: Notes) {
    enum class State { ALONE, LOOKING, TOGETHER, AWAY, NO_WIFI, STRANGER }

    private class NoWifi : IOException("Mobil není na Wi-Fi.")

    private val prefs = app.getSharedPreferences("pocitac", Context.MODE_PRIVATE)
    private val main = Handler(Looper.getMainLooper())
    private val signal = Object()
    private val oneAtATime = Any()
    private var visible = false
    private var nudged = false
    private var worker: Thread? = null

    @Volatile var pairing: Pairing? = prefs.getString("kod", null)?.let(Pairing::load)
        private set

    @Volatile var state = if (pairing == null) State.ALONE else State.LOOKING
        private set

    @Volatile var computer: String = prefs.getString("jmeno", "").orEmpty()
        private set

    @Volatile var last: LocalDateTime? = prefs.getString("naposledy", null)?.let(LocalDateTime::parse)
        private set

    /** Volá se v hlavním vlákně. */
    var onState: (() -> Unit)? = null

    fun pair(new: Pairing) {
        // Jiný kód znamená počítač, který z našich lístků ještě nic neviděl.
        synchronized(oneAtATime) { if (new.cert != pairing?.cert) notes.forgetComputer() }
        pairing = new
        last = null
        prefs.edit().putString("kod", new.store()).remove("naposledy").apply()
        report(State.LOOKING)
        SyncJob.keepComing(app)
        nudge()
        start()
    }

    fun unpair() {
        pairing = null
        last = null
        computer = ""
        prefs.edit().clear().apply()
        SyncJob.stop(app)
        report(State.ALONE)
        nudge()
    }

    private fun report(new: State) {
        state = new
        main.post { onState?.invoke() }
    }

    // ------------------------------------------------------------ dokud je aplikace vidět

    fun start() = synchronized(signal) {
        visible = true
        if (pairing == null || worker != null) return
        worker = thread(name = "počítač") { stayConnected() }
    }

    fun stop() {
        synchronized(signal) {
            visible = false
            signal.notifyAll()
        }
        if (pairing != null && notes.everything().any { !it.synced }) SyncJob.soon(app)
    }

    /** Něco se změnilo, nečekej na další kolo. */
    fun nudge() = synchronized(signal) {
        nudged = true
        signal.notifyAll()
    }

    private fun stayConnected() {
        var link: Link? = null
        var with: Pairing? = null
        var sync = Sync(notes)
        var failures = 0
        while (true) {
            val wanted = pairing
            val closing = synchronized(signal) {
                nudged = false
                !visible
            }
            if (link != null && wanted?.cert != with?.cert) {
                link.close()
                link = null
            }
            // Před odchodem ještě jedno kolo, ať odejde i poslední změna.
            val finished = wanted == null || closing && (link == null || notes.everything().all { it.synced })
            if (!finished) {
                try {
                    val open = link ?: open(wanted!!).also {
                        link = it
                        with = wanted
                        sync = Sync(notes)
                    }
                    synchronized(oneAtATime) { if (pairing?.cert == with?.cert) sync.round(open) }
                    failures = 0
                    together(open.computer)
                } catch (e: IOException) {
                    link?.close()
                    link = null
                    failures++
                    report(reason(e))
                }
            }
            synchronized(signal) {
                if (pairing == null || !visible) {
                    worker = null
                    link?.close()
                    return
                }
                if (!nudged) signal.wait(if (failures == 0) POLL else (POLL shl failures.coerceAtMost(4)))
            }
        }
    }

    /** Jedno kolo na pozadí. */
    fun once() {
        val wanted = pairing ?: return
        synchronized(signal) { if (worker != null) return }
        try {
            open(wanted).use { link ->
                synchronized(oneAtATime) { if (pairing?.cert == wanted.cert) Sync(notes).round(link) }
                together(link.computer)
            }
        } catch (e: IOException) {
            report(reason(e))
        }
    }

    private fun together(name: String) {
        computer = name
        last = LocalDateTime.now()
        prefs.edit().putString("jmeno", name).putString("naposledy", last.toString()).apply()
        report(if (pairing == null) State.ALONE else State.TOGETHER)
    }

    private fun reason(e: IOException) = when {
        pairing == null -> State.ALONE
        e is NoWifi -> State.NO_WIFI
        generateSequence<Throwable>(e) { it.cause }.any { it is CertificateException } -> State.STRANGER
        else -> State.AWAY
    }

    // ------------------------------------------------------------ domácí síť

    private fun open(pairing: Pairing): Link {
        val network = home() ?: throw NoWifi()
        val connect = { to: Pairing -> Link.connect(to, Build.MODEL) { network.socketFactory.createSocket() } }
        return try {
            connect(pairing)
        } catch (e: IOException) {
            if (reason(e) == State.STRANGER) throw e
            val found = DatagramSocket().use {
                network.bindSocket(it)
                it.broadcast = true
                pairing.search(it, everyone())
            } ?: throw e
            connect(found).also {
                this.pairing = found
                prefs.edit().putString("kod", found.store()).apply()
            }
        }
    }

    /** Wi-Fi i bez internetu. Přes mobilní data by se domácí počítač stejně nenašel. */
    private fun home(): Network? {
        val manager = app.getSystemService(ConnectivityManager::class.java)
        @Suppress("DEPRECATION")
        return manager.allNetworks.find {
            val can = manager.getNetworkCapabilities(it) ?: return@find false
            !can.hasTransport(NetworkCapabilities.TRANSPORT_VPN) &&
                (can.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || can.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))
        }
    }

    private fun everyone(): List<InetAddress> {
        val networks = NetworkInterface.getNetworkInterfaces()?.toList().orEmpty().filter { it.isUp && !it.isLoopback }
        val local = networks.flatMap { it.interfaceAddresses }.filter { it.address is Inet4Address }.mapNotNull { it.broadcast }
        return local + InetAddress.getByName("255.255.255.255")
    }

    private companion object {
        /** Za jak dlouho se změna z počítače objeví v otevřeném mobilu. */
        const val POLL = 2_500L
    }
}

/** Srovnání na pozadí, když je mobil na Wi-Fi. */
class SyncJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        thread(name = "na pozadí") {
            (application as App).syncing.once()
            PaperWidget.update(this)
            jobFinished(params, false)
        }
        return true
    }

    /** Systém nás utnul. Co se nestihlo, srovná další kolo. */
    override fun onStopJob(params: JobParameters) = false

    companion object {
        private const val REGULAR = 1
        private const val SOON = 2

        private fun job(context: Context, id: Int) = JobInfo.Builder(id, ComponentName(context, SyncJob::class.java))
            .setRequiredNetworkType(JobInfo.NETWORK_TYPE_UNMETERED)

        private fun scheduler(context: Context) = context.getSystemService(JobScheduler::class.java)

        fun keepComing(context: Context) {
            scheduler(context).schedule(job(context, REGULAR).setPeriodic(30 * 60_000L).setPersisted(true).build())
        }

        fun soon(context: Context) {
            scheduler(context).schedule(job(context, SOON).setMinimumLatency(3_000).build())
        }

        fun stop(context: Context) = listOf(REGULAR, SOON).forEach(scheduler(context)::cancel)
    }
}
