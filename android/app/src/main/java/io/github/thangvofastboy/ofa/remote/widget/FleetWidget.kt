package io.github.thangvofastboy.ofa.remote.widget

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.text.format.DateUtils
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.LocalSize
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.lazy.LazyColumn
import androidx.glance.appwidget.lazy.items
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.color.ColorProvider
import androidx.glance.layout.Alignment
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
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

private val NARROW = 200.dp

private val PRIMARY = ColorProvider(day = Color(0xFF111827), night = Color(0xFFF4F1E9))
private val SECONDARY = ColorProvider(day = Color(0xFF5B6475), night = Color(0xFF8E98A8))
private val SURFACE = ColorProvider(day = Color(0xFFF4F1E9), night = Color(0xFF111827))
private val GOOD = ColorProvider(day = Color(0xFF16A34A), night = Color(0xFF22C55E))
private val WARN = ColorProvider(day = Color(0xFFD97706), night = Color(0xFFF59E0B))

/**
 * Home-screen widget: one row per paired computer with its agent counts and when they were taken. It
 * only reads what the watcher saved (the "fleet" snapshot) and the paired list; it never asks a
 * computer, so it holds no token and no agent name.
 */
class FleetWidget : GlanceAppWidget() {
    // The layout switches on the width the host gives, so a 2x2 and a 4x2 each fit.
    override val sizeMode = SizeMode.Exact

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val localized = Language.wrap(context)
        val rows = withContext(Dispatchers.IO) { load(localized) }
        val now = System.currentTimeMillis()
        provideContent { Widget(localized, rows, now) }
    }

    companion object {
        private fun load(context: Context): List<WidgetRow> {
            val prefs = context.getSharedPreferences(FLEET_PREFS, Context.MODE_PRIVATE)
            // A value of another type (a tampered file) throws; it reads as nothing saved.
            val text = try { prefs.getString(FLEET_KEY, null) } catch (_: ClassCastException) { null }
            val snapshot = decodeFleet(text)
            // A token is opened only to tell a refused pairing, by its hash. With none refused, a
            // redraw asks Keystore nothing: often a cold process, whose opened-token cache is empty.
            val store = Store(context)
            return widgetRows(snapshot, if (snapshot.refused.isEmpty()) store.loadUnopened() else store.load())
        }

        /**
         * Asks every placed widget to draw again. Safe from any thread and a no-op with none placed.
         * It sends the receiver's own update broadcast. The receiver is exported, so any app can send
         * the same: the worst that does is force a redraw of data this widget already reads.
         */
        fun refresh(context: Context) {
            MiniWidget.refresh(context)
            val receiver = ComponentName(context, FleetWidgetReceiver::class.java)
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

class FleetWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = FleetWidget()
}

/** Opens the app on `origin`'s Agents tab, or just the app when `origin` is null. */
private fun openIntent(context: Context, origin: String?): Intent {
    val intent = Intent(context, MainActivity::class.java)
        // CLEAR_TOP + SINGLE_TOP hand an app that is already open to onNewIntent instead of stacking a second one.
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    if (origin == null) return intent
    // Rows differ only by extras, which PendingIntent ignores; a data Uri per row keeps them apart.
    return intent.setData(Uri.fromParts("ofa-widget", origin, null)).putExtra(EXTRA_ORIGIN, origin).putExtra(EXTRA_TAB, TAB_AGENTS)
}

@Composable
private fun Widget(context: Context, rows: List<WidgetRow>, now: Long) {
    val narrow = LocalSize.current.width < NARROW
    Column(
        GlanceModifier.fillMaxSize().appWidgetBackground().background(SURFACE).cornerRadius(20.dp).padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        if (rows.isEmpty()) {
            Text(
                context.getString(R.string.widget_empty),
                GlanceModifier.fillMaxWidth().clickable(actionStartActivity(openIntent(context, null))),
                style = TextStyle(color = SECONDARY, fontSize = 12.sp),
            )
            return@Column
        }
        LazyColumn(GlanceModifier.fillMaxSize()) {
            items(rows, itemId = { it.origin.hashCode().toLong() }) { row -> ComputerRow(context, row, now, narrow) }
        }
    }
}

@Composable
private fun ComputerRow(context: Context, row: WidgetRow, now: Long, narrow: Boolean) {
    Column(
        GlanceModifier.fillMaxWidth().padding(vertical = 4.dp).clickable(actionStartActivity(openIntent(context, row.origin))),
    ) {
        Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                row.label,
                GlanceModifier.defaultWeight(),
                style = TextStyle(color = PRIMARY, fontSize = 13.sp, fontWeight = FontWeight.Bold),
                maxLines = 1,
            )
            val polled = (row.state as? RowState.Counts)?.let { pollTime(context, it.at, now) }
            if (polled != null) Text(polled, style = TextStyle(color = SECONDARY, fontSize = 11.sp), maxLines = 1)
        }
        when (val state = row.state) {
            is RowState.Counts -> Counts(context, state, narrow)
            RowState.NoData -> Text(context.getString(R.string.widget_no_data), style = TextStyle(color = SECONDARY, fontSize = 12.sp))
            RowState.Refused -> Text(context.getString(R.string.widget_refused), style = TextStyle(color = WARN, fontSize = 12.sp))
        }
    }
}

/** "● 3 running · 1 waiting · 2 done", the waiting count orange; one count a line on a narrow widget. */
@Composable
private fun Counts(context: Context, counts: RowState.Counts, narrow: Boolean) {
    val dot = when {
        counts.waiting > 0 -> WARN
        counts.working > 0 -> GOOD
        else -> SECONDARY
    }
    val working = context.getString(R.string.widget_working, counts.working)
    val waiting = context.getString(R.string.widget_waiting, counts.waiting)
    val done = context.getString(R.string.widget_done, counts.done)
    val waitingColor = if (counts.waiting > 0) WARN else SECONDARY
    if (!narrow) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("●", style = TextStyle(color = dot, fontSize = 12.sp))
            Gap(6.dp)
            Text(working, style = TextStyle(color = PRIMARY, fontSize = 12.sp))
            Separator()
            Text(waiting, style = TextStyle(color = waitingColor, fontSize = 12.sp, fontWeight = FontWeight.Bold))
            Separator()
            Text(done, style = TextStyle(color = PRIMARY, fontSize = 12.sp))
        }
        return
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text("●", style = TextStyle(color = dot, fontSize = 12.sp))
        Gap(6.dp)
        Text(working, style = TextStyle(color = PRIMARY, fontSize = 12.sp))
    }
    Text(waiting, style = TextStyle(color = waitingColor, fontSize = 12.sp, fontWeight = FontWeight.Bold))
    Text(done, style = TextStyle(color = PRIMARY, fontSize = 12.sp))
}

@Composable
private fun Gap(width: Dp) = Spacer(GlanceModifier.width(width))

@Composable
private fun Separator() = Text(" · ", style = TextStyle(color = SECONDARY, fontSize = 12.sp))

/**
 * When the counts were taken, as a clock time and, on another day, the date too. Not "5 min ago":
 * the widget redraws only on a change, so a relative age would be wrong by the time it is read.
 */
private fun pollTime(context: Context, at: Long, now: Long): String {
    val flags = DateUtils.FORMAT_SHOW_TIME or if (sameDay(at, now)) 0 else DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_NO_YEAR or DateUtils.FORMAT_ABBREV_MONTH
    return DateUtils.formatDateTime(context, at, flags)
}
