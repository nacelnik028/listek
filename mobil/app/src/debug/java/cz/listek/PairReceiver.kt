package cz.listek

import android.appwidget.AppWidgetManager
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import cz.listek.core.Pairing

class PairReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.hasExtra("plocha")) {
            val manager = context.getSystemService(AppWidgetManager::class.java)
            manager.requestPinAppWidget(ComponentName(context, PaperWidget::class.java), null, null)
            return
        }
        val syncing = (context.applicationContext as App).syncing
        intent.getStringExtra("kod")?.let(Pairing::parse)?.let(syncing::pair) ?: syncing.unpair()
    }
}
