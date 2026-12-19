package io.github.thangvofastboy.ofa.remote.widget

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.color.ColorProvider
import androidx.glance.layout.Alignment
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.padding
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import io.github.thangvofastboy.ofa.remote.FLEET_KEY
import io.github.thangvofastboy.ofa.remote.FLEET_PREFS
import io.github.thangvofastboy.ofa.remote.Language
import io.github.thangvofastboy.ofa.remote.MainActivity
import io.github.thangvofastboy.ofa.remote.R
import io.github.thangvofastboy.ofa.remote.Store
import io.github.thangvofastboy.ofa.remote.decodeFleet
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private val MINI_PRIMARY = ColorProvider(day = Color(0xFF111827), night = Color(0xFFF4F1E9))
private val MINI_SURFACE = ColorProvider(day = Color(0xFFF4F1E9), night = Color(0xFF111827))
private val MINI_GOOD = ColorProvider(day = Color(0xFF16A34A), night = Color(0xFF22C55E))
private val MINI_WARN = ColorProvider(day = Color(0xFFD97706), night = Color(0xFFF59E0B))
private val MINI_MUTED = ColorProvider(day = Color(0xFF5B6475), night = Color(0xFF8E98A8))

/** Compact 2x1 home-screen strip summarizing active vs. blocked agents at a glance. */
class MiniWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Exact

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val localized = Language.wrap(context)
        val (working, waiting, hosts) = withContext(Dispatchers.IO) { loadSummary(localized) }
        provideContent { MiniContent(localized, working, waiting, hosts) }
    }

    companion object {
        private fun loadSummary(context: Context): Triple<Int, Int, Int> {
            val prefs = context.getSharedPreferences(FLEET_PREFS, Context.MODE_PRIVATE)
            val text = try { prefs.getString(FLEET_KEY, null) } catch (_: ClassCastException) { null }
            val snapshot = decodeFleet(text)
            val store = Store(context)
            val servers = if (snapshot.refused.isEmpty()) store.loadUnopened() else store.load()
            val rows = widgetRows(snapshot, servers)
            var working = 0
            var waiting = 0
            rows.forEach { row ->
                val counts = row.state as? RowState.Counts ?: return@forEach
                working += counts.working
                waiting += counts.waiting
            }
            return Triple(working, waiting, servers.size)
        }

        fun refresh(context: Context) {
            val receiver = ComponentName(context, MiniWidgetReceiver::class.java)
            val ids = AppWidgetManager.getInstance(context).getAppWidgetIds(receiver)
            if (ids.isEmpty()) return
            context.sendBroadcast(
                Intent(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
                    .setComponent(receiver)
                    .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids),
            )
        }
    }
}

class MiniWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = MiniWidget()
}

@Composable
private fun MiniContent(context: Context, working: Int, waiting: Int, hosts: Int) {
    val openApp = Intent(context, MainActivity::class.java)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    Row(
        GlanceModifier
            .fillMaxSize()
            .appWidgetBackground()
            .background(MINI_SURFACE)
            .cornerRadius(16.dp)
            .clickable(actionStartActivity(openApp))
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = "OFA",
            style = TextStyle(color = MINI_PRIMARY, fontWeight = FontWeight.Bold, fontSize = 14.sp),
        )
        Spacer(GlanceModifier.defaultWeight())
        if (hosts == 0) {
            Text(
                text = context.getString(R.string.mini_widget_empty),
                style = TextStyle(color = MINI_MUTED, fontSize = 12.sp),
            )
        } else {
            Text(
                text = context.getString(R.string.mini_widget_run, working),
                style = TextStyle(color = MINI_GOOD, fontWeight = FontWeight.Medium, fontSize = 12.sp),
            )
            if (waiting > 0) {
                Spacer(GlanceModifier.width(8.dp))
                Text(
                    text = context.getString(R.string.mini_widget_wait, waiting),
                    style = TextStyle(color = MINI_WARN, fontWeight = FontWeight.Bold, fontSize = 12.sp),
                )
            }
        }
    }
}
