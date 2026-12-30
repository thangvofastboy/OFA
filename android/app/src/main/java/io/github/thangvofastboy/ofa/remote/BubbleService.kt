package io.github.thangvofastboy.ofa.remote

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.SharedPreferences
import android.content.pm.ServiceInfo
import android.content.res.Configuration
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.ImageView
import androidx.compose.ui.graphics.toArgb
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import io.github.thangvofastboy.ofa.remote.widget.FleetWidget
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.abs

private const val SCREEN_OFF_POLL_MS = 15_000L

/**
 * How long the watch loop sleeps after a round with nothing polled, or null to wait for a wake.
 * Screen off, it waits for both the screen-off cadence and the next computer due, so computers all
 * backing off or refused leave it asleep instead of waking each second.
 */
internal fun watchSleepMs(
    visible: Boolean,
    interactive: Boolean,
    screenOffPoll: Boolean,
    screenOffNextAt: Long,
    nextDue: Long?,
    now: Long,
): Long? = when {
    visible || nextDue == null -> null
    interactive -> (nextDue - now).coerceAtLeast(0)
    screenOffPoll -> (maxOf(screenOffNextAt, nextDue) - now).coerceAtLeast(1_000L)
    else -> null
}

/**
 * Background monitor & optional floating OFA overlay:
 * - Always polls paired computers when [Prefs.alerts] or [Prefs.bubble] is on, posting system
 *   notifications for agent questions/prompts (`blocked`), pending proposals, and PC/agent events
 *   without requiring `SYSTEM_ALERT_WINDOW`.
 * - Draws the floating draggable status dot overlay only when [Prefs.bubble] AND overlay permission
 *   are enabled.
 */
class BubbleService : Service() {
    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(Language.wrap(newBase))

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var bubble: View? = null
    private var dot: View? = null
    private lateinit var windows: WindowManager
    private var dotColor = Palette.good
    // Polls and notices, with the notices on screen; only the watch loop touches it. It starts
    // from the saved state, so the notices a background job left are kept and still tracked.
    private lateinit var round: FleetRound
    // The abilities the loaded notices were drawn with, for computers not asked yet this run.
    private var loadedAbilities = emptyMap<String, Abilities>()
    // What was last saved of the round's state, so an unchanged round writes nothing.
    private var savedNotices: NoticeState? = null
    @Volatile private var prefsDirty = false
    // Re-checks the gate and the schedule; a wake never polls a server before it is due.
    private val wake = Channel<Unit>(Channel.CONFLATED)
    private val screen = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            wake.trySend(Unit)
        }
    }
    private var screenRegistered = false
    // A field: SharedPreferences holds its listeners weakly.
    // On Store (pairings) and on the settings file (the app lock).
    private val prefsChanged = SharedPreferences.OnSharedPreferenceChangeListener { _, _ ->
        prefsDirty = true
        wake.trySend(Unit)
    }
    // The system refused the bubble once; said once, not on every return to the background.
    private var overlayRefused = false

    private val visibility = object : DefaultLifecycleObserver {
        // The app's own screens show everything; the bubble is for the rest.
        override fun onStart(owner: LifecycleOwner) {
            hide()
            wake.trySend(Unit)
        }

        override fun onStop(owner: LifecycleOwner) {
            show()
            wake.trySend(Unit)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        Palette.followSystem(newConfig)
    }

    private fun enterForeground(): Boolean {
        channel()
        val overlayMode = Prefs.bubble(this) && Settings.canDrawOverlays(this)
        val notification = Notification.Builder(this, CHANNEL_STATUS)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle(getString(if (overlayMode) R.string.bubble_running else R.string.alerts_running))
            .setContentIntent(openApp())
            .setOngoing(true)
            .addAction(exitAction())
            .build()
        // A ROM may refuse the special-use type, so the plain call is tried
        // too. If both fail there is no clean way out: Android ends an app
        // whose foreground-started service never reaches the foreground. The
        // usual refusal, starting from the background, is caught earlier,
        // where `start` is called.
        return runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                startForeground(STATUS_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(STATUS_ID, notification)
            }
        }.recoverCatching { startForeground(STATUS_ID, notification) }.isSuccess
    }

    override fun onCreate() {
        super.onCreate()
        // The service can run without any activity, so it reads the look itself.
        Palette.load(applicationContext)
        Palette.followSystem(resources.configuration)
        windows = getSystemService(WINDOW_SERVICE) as WindowManager
        val foreground = enterForeground()
        // startForeground was called (or failed for good), so stopService no longer crashes the app.
        starting = false
        if (!foreground) {
            stopSelf()
            return
        }
        // A sticky restart after a kill while exited or hibernating, or a stop that came while
        // starting: the foreground contract is met, then it ends without setting anything up.
        if (endsNow() || stopWanted) {
            stopSelf()
            return
        }
        running = true
        ProcessLifecycleOwner.get().lifecycle.addObserver(visibility)
        if (Prefs.bubble(this) && Settings.canDrawOverlays(this) && !appVisible()) {
            show()
        }
        // Screen off closes the gate and screen on reopens it, so the loop sleeps
        // instead of waking every poll to check. System broadcasts still reach a
        // receiver that is not exported.
        val filter = IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(Intent.ACTION_SCREEN_OFF) }
        ContextCompat.registerReceiver(this, screen, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        screenRegistered = true
        WATCHED_PREFS.forEach { getSharedPreferences(it, MODE_PRIVATE).registerOnSharedPreferenceChangeListener(prefsChanged) }
        Prefs.load(this)
        scope.launch {
            // Read off the main thread; only what is still on screen is taken over.
            val saved = withContext(Dispatchers.IO) { loadShownNoticeState(this@BubbleService) }
            loadedAbilities = saved.shownAbilities
            round = FleetRound(saved)
            round.clearStale(this@BubbleService)
            saveNotices()
            watch()
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!enterForeground() || endsNow() || stopWanted) {
            stopWanted = false
            stopSelf()
            return START_NOT_STICKY
        }
        // Brought back after a low-memory kill; enterForeground already copes with a refused restart.
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        stopping = false
        // onCreate returns early when the service never reached the foreground.
        if (screenRegistered) {
            unregisterReceiver(screen)
            WATCHED_PREFS.forEach { getSharedPreferences(it, MODE_PRIVATE).unregisterOnSharedPreferenceChangeListener(prefsChanged) }
        }
        ProcessLifecycleOwner.get().lifecycle.removeObserver(visibility)
        hide()
        scope.cancel()
        super.onDestroy()
    }

    /**
     * The only owner of the fleet: each round polls the computers due, together, then folds every
     * outcome into one [next] with the whole Store. Between rounds it sleeps until the next
     * computer is due, or until the screen, the app's visibility or the pairings change.
     */
    private suspend fun watch() {
        val power = getSystemService(PowerManager::class.java)
        val store = Store(this)
        // A computer's `approve` setting, and when its overview was last asked (monotonic).
        val approve = mutableMapOf<Pairing, Boolean>()
        val overviewTried = mutableMapOf<Pairing, Long>()
        // Refusals survive a restart here, so a refused token is not sent once more each time.
        val prefs = getSharedPreferences(FLEET_PREFS, MODE_PRIVATE)
        // A value of another type (a tampered file) throws; it reads as nothing saved.
        var saved = decodeFleet(try { prefs.getString(FLEET_KEY, null) } catch (_: ClassCastException) { null })
        var fleet = saved.restore()
        var screenOffNextAt = 0L
        while (scope.isActive) {
            if (prefsDirty) {
                prefsDirty = false
                Prefs.load(this)
            }
            val bubbleWanted = Prefs.bubble(this) && Settings.canDrawOverlays(this)
            val alertsWanted = Prefs.alerts(this)
            val bgPollMs = bgPollMs(Prefs.runMode, Prefs.backgroundPollSec)
            val screenOffPoll = alertsWanted && Prefs.notifyScreenOff
            if (bubbleWanted && !appVisible()) show() else if (!bubbleWanted) hide()
            if (!bubbleWanted && !alertsWanted) {
                stopSelf()
                break
            }
            val nowMs = SystemClock.elapsedRealtime()
            val interactive = power.isInteractive
            val canPoll = !appVisible() && (interactive || (screenOffPoll && nowMs >= screenOffNextAt))
            fleet = fleet.next(withContext(Dispatchers.IO) { store.load() }, emptyMap(), nowMs, System.currentTimeMillis(), pollIntervalMs = bgPollMs)
            val due = if (canPoll) fleet.due(nowMs) else emptyList()
            val eventBatch = mutableMapOf<String, List<RemoteNotice>>()
            if (due.isNotEmpty()) {
                val asked = SystemClock.elapsedRealtime()
                if (!interactive) screenOffNextAt = asked + bgPollMs
                val polled = round.pollAll(due) { overviewDue(overviewTried[it.key()], asked) }
                polled.forEach {
                    if (it.askedOverview) overviewTried[it.server.key()] = asked
                    it.approve?.let { value -> approve[it.server.key()] = value }
                    eventBatch[it.server.origin] = it.events
                }
                val results = polled.associate { it.server to it.poll }
                fleet = fleet.next(withContext(Dispatchers.IO) { store.load() }, results, SystemClock.elapsedRealtime(), System.currentTimeMillis(), pollIntervalMs = bgPollMs)
            }
            val keys = fleet.servers.mapTo(mutableSetOf()) { it.server.key() }
            val origins = fleet.servers.mapTo(mutableSetOf()) { it.server.origin }
            approve.keys.retainAll(keys)
            overviewTried.keys.retainAll(keys)
            NoticeLedger.retainOrigins(this, origins)
            round.retainOrigins(origins)
            paint(fleet, withContext(Dispatchers.IO) { store.last() })
            val abilities = fleet.servers.associate { state ->
                val origin = state.server.origin
                origin to Abilities(approve[state.server.key()] ?: loadedAbilities[origin]?.approve, ReplyRefusals.contains(origin))
            }
            if (alertsWanted) {
                val before = round.state().kept
                round.notices(this, fleet, abilities, eventBatch) {
                    if (prefsDirty) {
                        prefsDirty = false
                        Prefs.load(this)
                    }
                }
                if (keepsForAnswer(Prefs.runMode, before, round.state().kept)) Tailnet.keepAlive(ANSWER_KEEP_MS)
            }
            saveNotices()
            val snapshot = fleet.snapshot(System.currentTimeMillis(), saved)
            if (!snapshot.sameContent(saved)) {
                prefs.edit { putString(FLEET_KEY, snapshot.encode()) }
                saved = snapshot
                FleetWidget.refresh(this)
            }
            if (due.isNotEmpty()) continue
            val sleepUntil = watchSleepMs(appVisible(), interactive, screenOffPoll, screenOffNextAt, fleet.nextDue(), SystemClock.elapsedRealtime())
            if (sleepUntil == null) wake.receive() else withTimeoutOrNull(sleepUntil) { wake.receive() }
        }
    }

    /** Saves the round's state for a later owner, only when it changed since the last save. */
    private suspend fun saveNotices() {
        val state = round.state()
        if (state == savedNotices) return
        // NonCancellable: a service stopping mid-encode still saves what it showed.
        val text = withContext(NonCancellable + Dispatchers.Default) { state.encode() }
        // Checked and written on Main, where Exit runs: after it the saved state was cleared and must stay so.
        if (AppExit.exited(this)) return
        saveEncodedNoticeState(this, text)
        savedNotices = state
    }

    /**
     * The dot shows the last-opened computer's last good poll; neutral until it has one, or once
     * it refused this phone, so another computer's colour never stays on it.
     */
    private fun paint(fleet: Fleet, last: Server?) {
        val state = last?.let { server -> fleet.servers.firstOrNull { it.server.key() == server.key() } }
        val agents = state?.agents?.takeUnless { state.refused }
        dotColor = when {
            agents == null -> Palette.good
            agents.agents.any { it.status == "blocked" } -> Palette.bad
            state.queue.isNotEmpty() -> Palette.warn
            else -> Palette.good
        }
        (dot?.background as? GradientDrawable)?.setColor(dotColor.toArgb())
    }

    private fun alert(text: String) {
        if (AppExit.exited(this)) return
        val title = if (Prefs.lock(this)) getString(R.string.alert_private) else text
        runCatching { getSystemService(NotificationManager::class.java).notify(ALERT_ID, Notifier.alertBuilder(this, title, null).build()) }
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun show() {
        if (bubble != null || !Prefs.bubble(this) || !Settings.canDrawOverlays(this)) return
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
                setColor(dotColor.toArgb())
                setStroke(2, Palette.canvas.toArgb())
            }
        }
        val frame = FrameLayout(this).apply {
            addView(icon, FrameLayout.LayoutParams(size, size))
            addView(status, FrameLayout.LayoutParams(dotSize, dotSize, Gravity.TOP or Gravity.END))
        }
        // The click, not the touch, opens the app, so TalkBack's double tap reaches it too.
        frame.setOnClickListener { startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
        frame.setOnTouchListener(Drag(params))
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

    /** Moves the bubble with the finger; a touch that barely moved is a click. */
    private inner class Drag(private val params: WindowManager.LayoutParams) : View.OnTouchListener {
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
                    runCatching { windows.updateViewLayout(view, params) }
                }
                MotionEvent.ACTION_UP -> {
                    if (abs(event.rawX - touchX) < TAP_SLOP && abs(event.rawY - touchY) < TAP_SLOP) {
                        view.performClick()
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

    /** Exit from the status notification; whoever holds a locked phone cannot pause the alerts. */
    private fun exitAction(): Notification.Action {
        val intent = PendingIntent.getBroadcast(
            this,
            0,
            Intent(this, NotificationActions::class.java).setAction(AppExit.ACTION),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val builder = Notification.Action.Builder(null, getString(R.string.exit_app_short), intent)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) builder.setAuthenticationRequired(true)
        return builder.build()
    }

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun channel() {
        statusChannel(this)
        Notifier.ensureChannels(this)
    }

    companion object {
        @Volatile private var running = false

        /** Whether this process's monitor runs; the periodic job skips its runs meanwhile. */
        internal val isRunning: Boolean get() = running

        // Between startForegroundService and onCreate's startForeground, stopService makes Android
        // end the app ("did not then call startForeground"); a stop then waits for onStartCommand.
        @Volatile private var starting = false
        @Volatile private var stopWanted = false

        // stopService was called and onDestroy has not run: `running` is still true, but a start must go through.
        @Volatile private var stopping = false
        private const val CHANNEL_STATUS = "bubble"

        /** The silent status channel, created if missing; the reply job's "sending" line uses it too. */
        internal fun statusChannel(context: Context): String {
            context.getSystemService(NotificationManager::class.java)?.createNotificationChannel(
                NotificationChannel(CHANNEL_STATUS, context.getString(R.string.bubble), NotificationManager.IMPORTANCE_MIN),
            )
            return CHANNEL_STATUS
        }
        private const val STATUS_ID = 1
        private const val ALERT_ID = 2
        // Never the notice state's file: each save would wake the loop again.
        internal val WATCHED_PREFS = listOf(Store.PREFS, Prefs.FILE)
        private const val TAP_SLOP = 12f

        /**
         * Whether a starting monitor ends at once: its plan stops it, or in Saver while hidden the
         * grace logic hands over to the periodic job. A sticky restart or a boot lands here.
         */
        private fun Context.endsNow(): Boolean = when (val plan = plan(this)) {
            BackgroundPlan.Hibernate -> Hibernate.endsService(this)
            else -> !keepsRunning(plan)
        }

        internal fun appVisible() =
            ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)

        /** The plan for the current settings, [RunMode], visibility and [AppExit]. */
        private fun plan(context: Context, hasComputers: Boolean? = null): BackgroundPlan {
            val wantOverlay = Prefs.bubble(context) && Settings.canDrawOverlays(context)
            return backgroundPlan(AppExit.exited(context), wantOverlay, Prefs.alerts(context), hasComputers, Prefs.runMode(context), appVisible())
        }

        /**
         * Starts or stops this monitor according to [Prefs.alerts], [Prefs.bubble], paired
         * computers, [Prefs.runMode] with the app's visibility, and [AppExit].
         */
        fun sync(context: Context, hasComputers: Boolean? = null) {
            when (plan(context, hasComputers)) {
                BackgroundPlan.Stop -> stop(context)
                BackgroundPlan.Start -> start(context)
                BackgroundPlan.Hibernate -> Hibernate.settle(context)
                BackgroundPlan.AskStore -> CoroutineScope(Dispatchers.IO).launch {
                    val app = context.applicationContext
                    val servers = Store(app).load()
                    withContext(Dispatchers.Main) {
                        // Asked again: Exit, the settings or the visibility may have changed while the pairings were read.
                        when (plan(app, servers.isNotEmpty())) {
                            BackgroundPlan.Start -> start(app)
                            BackgroundPlan.Hibernate -> Hibernate.settle(app)
                            BackgroundPlan.Stop, BackgroundPlan.AskStore -> stop(app)
                        }
                    }
                }
            }
        }

        /** False when the system would not start it, which some phones do under battery rules. */
        fun start(context: Context): Boolean {
            stopWanted = false
            if (running && !stopping) return true
            return runCatching { context.startForegroundService(Intent(context, BubbleService::class.java)) }
                .onSuccess { starting = true }.isSuccess
        }

        fun stop(context: Context) {
            if (starting) {
                stopWanted = true
                return
            }
            if (running) stopping = true
            context.stopService(Intent(context, BubbleService::class.java))
        }
    }
}
