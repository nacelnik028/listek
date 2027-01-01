package cz.listek

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.text.SpannableStringBuilder
import android.text.StaticLayout
import android.view.View
import android.widget.RemoteViews
import cz.listek.core.Note
import cz.listek.core.Text

/** Kousek papíru na ploše. Nahoře se klepnutím začne psát, pod tím je poslední lístek. */
class PaperWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = update(context)

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle?) =
        update(context)

    companion object {
        fun update(context: Context) {
            val manager = AppWidgetManager.getInstance(context) ?: return
            val ids = manager.getAppWidgetIds(ComponentName(context, PaperWidget::class.java))
            if (ids.isEmpty()) return
            val note = (context.applicationContext as App).notes.all().firstOrNull()
            for (id in ids) manager.updateAppWidget(id, views(context, manager.getAppWidgetOptions(id), note))
        }

        private fun views(context: Context, options: Bundle, note: Note?): RemoteViews {
            val density = context.resources.displayMetrics.density
            val size = { key: String, usual: Int -> ((options.getInt(key).takeIf { it > 0 } ?: usual) * density).toInt() }
            // Na výšku je widget užší a vyšší, na šířku naopak. Obrázek se do druhé polohy přizpůsobí.
            val width = size(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250).coerceAtMost(1600)
            val height = size(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 110).coerceAtMost(1600)
            val views = RemoteViews(context.packageName, R.layout.widget)
            if (Build.VERSION.SDK_INT >= 31) {
                val (day, night) = listOf(false, true).map { Icon.createWithBitmap(draw(context, width, height, note, it)) }
                views.setIcon(R.id.papir, "setImageIcon", day, night)
            } else {
                views.setImageViewBitmap(R.id.papir, draw(context, width, height, note, isNight(context)))
            }
            views.setOnClickPendingIntent(R.id.novy, tap(context, 1, MainActivity.NEW, null))
            views.setViewVisibility(R.id.posledni, if (note == null) View.GONE else View.VISIBLE)
            if (note != null) {
                views.setOnClickPendingIntent(R.id.posledni, tap(context, 2, MainActivity.OPEN, note.id))
                views.setContentDescription(R.id.posledni, Text.title(note.text))
            }
            return views
        }

        private fun tap(context: Context, code: Int, action: String, id: String?) = PendingIntent.getActivity(
            context, code, MainActivity.intent(context, action, id),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        fun draw(context: Context, width: Int, height: Int, note: Note?, night: Boolean): Bitmap {
            val paper = Paper(context, night)
            val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            val (w, h) = width.toFloat() to height.toFloat()
            // První řádek je vystředěný v ploše pro prst, ostatní jdou po linkách.
            val first = paper.touch() / 2f + 5.5f * paper.u
            paper.sheet(canvas, w, h)
            paper.rules(canvas, w, 0f, h, first + paper.ruleDrop)
            paper.marginLine(canvas, h)

            val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = paper.palette.ink }
            val left = paper.textLeft.toFloat()
            canvas.drawRect(left, first - 14 * paper.u, left + 2 * paper.u, first + 3 * paper.u, ink)
            canvas.drawText("Napiš si…", left + 6 * paper.u, first, paper.text(paper.hand, Paper.BODY, paper.palette.pencil))

            if (note != null) {
                val text = SpannableStringBuilder(note.text.trimStart('\n').take(1200))
                val skipped = note.text.length - note.text.trimStart('\n').length
                val marks = note.marks.map { it.copy(start = it.start - skipped, end = minOf(it.end - skipped, text.length)) }
                    .filter { it.start in 0 until it.end }
                val lines = Text.lines(text)
                PageStyle(paper).apply(text, lines)
                val natural = paper.metrics.descent - paper.metrics.ascent
                val room = (width - paper.textLeft - paper.textRight).coerceAtLeast(1)
                val page = StaticLayout.Builder.obtain(text, 0, text.length, paper.body, room)
                    .setIncludePad(false)
                    .setLineSpacing((paper.lineHeight - natural).toFloat(), 1f)
                    .apply { if (Build.VERSION.SDK_INT >= 28) setUseLineSpacingFromFallbacks(false) }
                    .build()
                canvas.translate(left, first + paper.lineHeight - paper.ascent)
                paper.under(canvas, page, text, lines, marks, null, 0, height)
                page.draw(canvas)
                paper.over(canvas, page, text, lines, marks, null, 0, height)
            }
            return rounded(bitmap, 18 * paper.density)
        }

        private fun rounded(bitmap: Bitmap, radius: Float): Bitmap {
            val out = Bitmap.createBitmap(bitmap.width, bitmap.height, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(out)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG)
            canvas.drawRoundRect(0f, 0f, out.width.toFloat(), out.height.toFloat(), radius, radius, paint)
            paint.xfermode = PorterDuffXfermode(PorterDuff.Mode.SRC_IN)
            canvas.drawBitmap(bitmap, 0f, 0f, paint)
            bitmap.recycle()
            return out
        }
    }
}
