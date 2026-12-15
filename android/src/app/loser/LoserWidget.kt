package app.loser

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.widget.RemoteViews
import java.io.File
import java.time.LocalDateTime
import org.json.JSONObject

/**
 * The home screen in miniature: today's calories left and the three add buttons. The app writes
 * files/widget.json whenever the number changes; the buttons open it through `loser://` links.
 */
class LoserWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        draw(context, manager, ids)
    }

    companion object {
        /** Redraws every Loser widget from widget.json. */
        fun refresh(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, LoserWidget::class.java))
            if (ids.isNotEmpty()) draw(context, manager, ids)
        }

        private fun draw(context: Context, manager: AppWidgetManager, ids: IntArray) {
            val data = try {
                JSONObject(File(context.filesDir, "widget.json").readText())
            } catch (_: Throwable) {
                null
            }
            val dark = data?.optBoolean("dark", true) ?: true
            // The diary day starts at 04:00. On a new one the app hasn't seen yet, the whole target is left.
            val today = LocalDateTime.now().minusHours(4).toLocalDate().toString()
            val fresh = data != null && data.optString("day") == today
            val over = fresh && data!!.optBoolean("over")
            val tone = if (fresh) data!!.optString("tone") else "ok"
            val number = when {
                data == null -> "—"
                fresh -> data.optString("left")
                else -> data.optString("target")
            }

            val look = Look(data, dark, over, tone, number)
            // Android 12 and newer pick the layout that fits the widget's size; older ones get the row.
            val views = if (android.os.Build.VERSION.SDK_INT >= 31) {
                RemoteViews(mapOf(
                    android.util.SizeF(150f, 40f) to views(context, R.layout.widget_row, false, look),
                    android.util.SizeF(260f, 115f) to views(context, R.layout.widget, true, look),
                ))
            } else {
                views(context, R.layout.widget_row, false, look)
            }
            manager.updateAppWidget(ids, views)
        }

        private class Look(val data: JSONObject?, val dark: Boolean, val over: Boolean, val tone: String, val number: String)

        private fun views(context: Context, layout: Int, labels: Boolean, look: Look): RemoteViews {
            val v = RemoteViews(context.packageName, layout)
            val dark = look.dark
            val over = look.over
            val tone = look.tone
            val number = look.number
            val text = if (dark) 0xFFFFFFFF.toInt() else 0xFF0A0A0A.toInt()
            val muted = if (dark) 0xFF6B6B6B.toInt() else 0xFF737373.toInt()
            val numberColor = when (tone) {
                "over" -> if (dark) 0xFFFF5A4F.toInt() else 0xFFDC2626.toInt()
                "warn" -> if (dark) 0xFFFFB020.toInt() else 0xFFC2700C.toInt()
                else -> text
            }
            v.setInt(R.id.root, "setBackgroundResource", if (dark) R.drawable.widget_bg_dark else R.drawable.widget_bg_light)
            v.setTextViewText(R.id.label, if (over) "OVER" else "REMAINING")
            v.setTextColor(R.id.label, muted)
            v.setTextViewText(R.id.kcal, number)
            v.setTextColor(R.id.kcal, numberColor)

            val plain = if (dark) R.drawable.widget_btn_dark else R.drawable.widget_btn_light
            val accent = if (dark) R.drawable.widget_btn_accent_dark else R.drawable.widget_btn_accent_light
            button(context, v, "food", R.id.btn_food, R.id.icon_food, if (labels) R.id.label_food else 0, plain, text)
            button(context, v, "scan", R.id.btn_scan, R.id.icon_scan, if (labels) R.id.label_scan else 0, accent, Color.BLACK)
            button(context, v, "weight", R.id.btn_weight, R.id.icon_weight, if (labels) R.id.label_weight else 0, plain, text)
            v.setOnClickPendingIntent(R.id.open, link(context, "home"))
            return v
        }

        private fun button(context: Context, v: RemoteViews, what: String, id: Int, icon: Int, label: Int, bg: Int, ink: Int) {
            v.setInt(id, "setBackgroundResource", bg)
            v.setInt(icon, "setColorFilter", ink)
            if (label != 0) v.setTextColor(label, ink)
            v.setOnClickPendingIntent(id, link(context, what))
        }

        /** Opens the app (the running one, if it is) at `loser://<what>`. */
        private fun link(context: Context, what: String): PendingIntent {
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse("loser://$what"), context, LoserActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            return PendingIntent.getActivity(context, what.hashCode(), intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        }
    }
}
