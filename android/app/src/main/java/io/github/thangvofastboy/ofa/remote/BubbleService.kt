package io.github.thangvofastboy.ofa.remote

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.provider.Settings
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.ImageView
import androidx.compose.ui.graphics.toArgb
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlin.math.abs

/**
 * A floating OFA icon over other apps while OFA Remote is in the background:
 * tap it to come back, drag it anywhere. Its dot turns amber when proposals
 * wait and red when an agent is blocked, and those raise a notification too.
 * OFA has no push server, so this service asks the last-opened computer every
 * [POLL_MS]; it runs only while the user keeps the bubble on in Settings.
 */
class BubbleService : Service() {
    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(Language.wrap(newBase))

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var bubble: View? = null
    private var dot: View? = null
    private lateinit var windows: WindowManager
    // What was last seen, so a notification fires on a change, not every poll.
    private var blockedSeen = emptySet<String>()
    private var waitingSeen = 0
    // The system refused the bubble once; said once, not on every return to the background.
    private var overlayRefused = false

    private val visibility = object : DefaultLifecycleObserver {
        // The app's own screens show everything; the bubble is for the rest.
        override fun onStart(owner: LifecycleOwner) = hide()
        override fun onStop(owner: LifecycleOwner) = show()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        windows = getSystemService(WINDOW_SERVICE) as WindowManager
        channel()
        val notification = Notification.Builder(this, CHANNEL_STATUS)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle(getString(R.string.bubble_running))
            .setContentIntent(openApp())
            .setOngoing(true)
            .build()
        // A ROM may refuse the special-use type, so the plain call is tried
        // too. If both fail there is no clean way out: Android ends an app
        // whose foreground-started service never reaches the foreground. The
        // usual refusal, starting from the background, is caught earlier,
        // where `start` is called.
        val foreground = runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                startForeground(STATUS_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(STATUS_ID, notification)
            }
        }.recoverCatching { startForeground(STATUS_ID, notification) }
        if (foreground.isFailure) {
            stopSelf()
            return
        }
        ProcessLifecycleOwner.get().lifecycle.addObserver(visibility)
        if (Settings.canDrawOverlays(this) && !appVisible()) {
            show()
        }
        scope.launch { watch() }
    }

    override fun onDestroy() {
        ProcessLifecycleOwner.get().lifecycle.removeObserver(visibility)
        hide()
        scope.cancel()
        super.onDestroy()
    }

    private suspend fun watch() {
        val power = getSystemService(PowerManager::class.java)
        val store = Store(this)
        var api: Api? = null
        var apiFor: Server? = null
        // The computer refused this token: asking again only adds to the failures
        // that lock its API for every phone. A new pairing is a new server.
        var refused: Server? = null
        var failures = 0
        while (scope.isActive) {
            // Battery: nobody sees a dot with the screen off, and while the app is
            // open its live feed already shows everything, so ask only otherwise.
            val wanted = power.isInteractive && !appVisible()
            val server = if (wanted) store.last() else null
            if (server != null && server != refused) {
                try {
                    // Kept across polls: it remembers the address check, so no lookup each time.
                    val client = api.takeIf { apiFor == server } ?: Api(server.origin, server.token).also {
                        api = it
                        apiFor = server
                    }
                    report(client.agents(), client.queue())
                    failures = 0
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: ApiError) {
                    if (failure.status == 401) refused = server else failures++
                } catch (_: Exception) {
                    // Unreachable for now (Tailscale off, computer asleep): try again later.
                    failures++
                }
            }
            // Each failure in a row doubles the wait, up to ten minutes.
            delay((POLL_MS shl failures.coerceAtMost(5)).coerceAtMost(MAX_POLL_MS))
        }
    }

    private fun appVisible() =
        ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)

    private fun report(agents: Agents, queue: List<Proposal>) {
        val blocked = agents.agents.filter { it.status == "blocked" }
        val newlyBlocked = blocked.filter { it.paneId !in blockedSeen }
        if (newlyBlocked.isNotEmpty()) {
            alert(getString(R.string.alert_blocked, newlyBlocked.joinToString { it.label }), BLOCKED_ID)
        }
        if (queue.size > waitingSeen) alert(resources.getQuantityString(R.plurals.alert_waiting, queue.size, queue.size), WAITING_ID)
        blockedSeen = blocked.mapTo(mutableSetOf()) { it.paneId }
        waitingSeen = queue.size
        val color = when {
            blocked.isNotEmpty() -> Palette.bad
            queue.isNotEmpty() -> Palette.warn
            else -> Palette.good
        }
        (dot?.background as? GradientDrawable)?.setColor(color.toArgb())
    }

    // Blocked and waiting have their own ids, so one does not replace the other.
    private fun alert(text: String, id: Int = ALERT_ID) {
        // With the app locked, agent names stay out of the notification itself:
        // the lock screen shows full content on many phones, and the app's lock
        // does not reach it.
        val private = getString(R.string.alert_private)
        val hidden = Notification.Builder(this, CHANNEL_ALERTS)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle("OFA")
            .setContentText(private)
            .build()
        val notification = Notification.Builder(this, CHANNEL_ALERTS)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle("OFA")
            .setContentText(if (Prefs.lock(this)) private else text)
            .setContentIntent(openApp())
            .setAutoCancel(true)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(hidden)
            .build()
        getSystemService(NotificationManager::class.java).notify(id, notification)
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun show() {
        if (bubble != null || !Settings.canDrawOverlays(this)) return
        val size = (56 * resources.displayMetrics.density).toInt()
        val dotSize = size / 4
        val params = WindowManager.LayoutParams(
            size,
            size,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = 0
            y = resources.displayMetrics.heightPixels / 3
        }
        val icon = ImageView(this).apply {
            setImageResource(R.mipmap.ic_launcher)
            contentDescription = getString(R.string.bubble)
        }
        val status = View(this).apply {
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Palette.good.toArgb())
                setStroke(2, Palette.canvas.toArgb())
            }
        }
        val frame = FrameLayout(this).apply {
            addView(icon, FrameLayout.LayoutParams(size, size))
            addView(status, FrameLayout.LayoutParams(dotSize, dotSize, Gravity.TOP or Gravity.END))
        }
        frame.setOnTouchListener(Drag(params) { startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) })
        // HyperOS and MIUI keep a second overlay switch of their own ("pop-up
        // windows while in the background"): canDrawOverlays() can say yes and
        // addView still throw. Then there is no bubble, but alerts still come.
        val added = runCatching { windows.addView(frame, params) }
        if (added.isFailure) {
            if (!overlayRefused) alert(getString(R.string.bubble_blocked))
            overlayRefused = true
            return
        }
        bubble = frame
        dot = status
    }

    private fun hide() {
        bubble?.let { runCatching { windows.removeView(it) } }
        bubble = null
        dot = null
    }

    /** Moves the bubble with the finger; a touch that barely moved is a tap. */
    private inner class Drag(private val params: WindowManager.LayoutParams, private val tap: () -> Unit) : View.OnTouchListener {
        private var startX = 0
        private var startY = 0
        private var touchX = 0f
        private var touchY = 0f

        override fun onTouch(view: View, event: MotionEvent): Boolean {
            when (event.action) {
                MotionEvent.ACTION_DOWN -> {
                    startX = params.x
                    startY = params.y
                    touchX = event.rawX
                    touchY = event.rawY
                }
                MotionEvent.ACTION_MOVE -> {
                    params.x = startX + (event.rawX - touchX).toInt()
                    params.y = startY + (event.rawY - touchY).toInt()
                    windows.updateViewLayout(view, params)
                }
                MotionEvent.ACTION_UP -> {
                    if (abs(event.rawX - touchX) < TAP_SLOP && abs(event.rawY - touchY) < TAP_SLOP) {
                        view.performClick()
                        tap()
                    } else {
                        // Snap smoothly to nearest screen edge
                        val screenWidth = resources.displayMetrics.widthPixels
                        val size = (56 * resources.displayMetrics.density).toInt()
                        params.x = if (params.x + size / 2 < screenWidth / 2) 16 else (screenWidth - size - 16)
                        runCatching { windows.updateViewLayout(view, params) }
                    }
                }
            }
            return true
        }
    }

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun channel() {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_STATUS, getString(R.string.bubble), NotificationManager.IMPORTANCE_MIN),
        )
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_ALERTS, getString(R.string.alerts), NotificationManager.IMPORTANCE_HIGH),
        )
    }

    companion object {
        private const val CHANNEL_STATUS = "bubble"
        private const val CHANNEL_ALERTS = "alerts"
        private const val STATUS_ID = 1
        private const val ALERT_ID = 2
        private const val BLOCKED_ID = 4
        private const val WAITING_ID = 5
        // ponytail: fixed poll; a server push (the live feed in a service) would cut it to zero.
        private const val POLL_MS = 30_000L
        private const val MAX_POLL_MS = 10 * 60_000L
        private const val TAP_SLOP = 12f

        /** False when the system would not start it, which some phones do under battery rules. */
        fun start(context: Context): Boolean =
            runCatching { context.startForegroundService(Intent(context, BubbleService::class.java)) }.isSuccess

        fun stop(context: Context) {
            context.stopService(Intent(context, BubbleService::class.java))
        }
    }
}
