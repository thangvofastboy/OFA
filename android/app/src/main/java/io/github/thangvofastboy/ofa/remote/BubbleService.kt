package io.github.thangvofastboy.ofa.remote

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.RemoteInput
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.SharedPreferences
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.Icon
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
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import io.github.thangvofastboy.ofa.remote.widget.FleetWidget
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.abs

/**
 * A floating OFA icon over other apps while OFA Remote is in the background:
 * tap it to come back, drag it anywhere. Its dot turns amber when proposals
 * wait and red when an agent is blocked on the last-opened computer, and those
 * raise a notification for every paired computer. OFA has no push server, so
 * this service asks each computer every [WATCH_POLL_MS]; it runs only while the
 * user keeps the bubble on in Settings.
 */
class BubbleService : Service() {
    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(Language.wrap(newBase))

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var bubble: View? = null
    private var dot: View? = null
    private lateinit var windows: WindowManager
    private var dotColor = Palette.good
    // The notices on screen and what they were drawn with; only the watch loop touches these.
    private var kept = emptySet<NoticeKey>()
    private var shownAbilities = emptyMap<String, Abilities>()
    private var shownLocked: Boolean? = null
    private var shownMore = emptyMap<String, Int>()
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
    private val prefsChanged = SharedPreferences.OnSharedPreferenceChangeListener { _, _ -> wake.trySend(Unit) }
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
        // Screen off closes the gate and screen on reopens it, so the loop sleeps
        // instead of waking every poll to check. System broadcasts still reach a
        // receiver that is not exported.
        val filter = IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(Intent.ACTION_SCREEN_OFF) }
        ContextCompat.registerReceiver(this, screen, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        screenRegistered = true
        WATCHED_PREFS.forEach { getSharedPreferences(it, MODE_PRIVATE).registerOnSharedPreferenceChangeListener(prefsChanged) }
        clearStale()
        scope.launch { watch() }
    }

    override fun onDestroy() {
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
        // Kept across polls: each remembers its address check, so no lookup each time.
        val apis = mutableMapOf<Pairing, Api>()
        // A computer's `approve` setting, and when its overview was last asked (monotonic).
        val approve = mutableMapOf<Pairing, Boolean>()
        val overviewTried = mutableMapOf<Pairing, Long>()
        // Refusals survive a restart here, so a refused token is not sent once more each time.
        val prefs = getSharedPreferences(FLEET_PREFS, MODE_PRIVATE)
        // A value of another type (a tampered file) throws; it reads as nothing saved.
        var saved = decodeFleet(try { prefs.getString(FLEET_KEY, null) } catch (_: ClassCastException) { null })
        var fleet = saved.restore()
        while (scope.isActive) {
            // Battery: nobody sees a dot with the screen off, and while the app is
            // open its live feed already shows everything, so ask only otherwise.
            val open = power.isInteractive && !appVisible()
            fleet = fleet.next(withContext(Dispatchers.IO) { store.load() }, emptyMap(), SystemClock.elapsedRealtime(), System.currentTimeMillis())
            val due = if (open) fleet.due(SystemClock.elapsedRealtime()) else emptyList()
            if (due.isNotEmpty()) {
                val asked = SystemClock.elapsedRealtime()
                val polled = coroutineScope {
                    due.map { server ->
                        val api = apis.getOrPut(server.key()) { Api(server.origin, server.token) }
                        val ask = overviewDue(overviewTried[server.key()], asked)
                        async {
                            val outcome = poll(api)
                            // Only a computer that answered is asked, so an unreachable one keeps "first sight".
                            val overview = ask && outcome is Poll.Done
                            val approval = if (overview) approval(api) else null
                            // An overview 401 refuses the computer just as an agents 401 does: never asked again.
                            val refused = (approval?.exceptionOrNull() as? ApiError)?.status == 401
                            Polled(server, if (refused) Poll.Rejected(401) else outcome, overview, approval?.getOrNull())
                        }
                    }.awaitAll()
                }
                polled.forEach {
                    if (it.askedOverview) overviewTried[it.server.key()] = asked
                    it.approve?.let { value -> approve[it.server.key()] = value }
                }
                val results = polled.associate { it.server to it.poll }
                fleet = fleet.next(withContext(Dispatchers.IO) { store.load() }, results, SystemClock.elapsedRealtime(), System.currentTimeMillis())
            }
            val keys = fleet.servers.mapTo(mutableSetOf()) { it.server.key() }
            apis.keys.retainAll(keys)
            approve.keys.retainAll(keys)
            overviewTried.keys.retainAll(keys)
            paint(fleet, withContext(Dispatchers.IO) { store.last() })
            val abilities = fleet.servers.associate { state ->
                state.server.origin to Abilities(approve[state.server.key()], ReplyRefusals.contains(state.server.origin))
            }
            notices(fleet, abilities)
            val snapshot = fleet.snapshot(System.currentTimeMillis(), saved)
            if (!snapshot.sameContent(saved)) {
                prefs.edit().putString(FLEET_KEY, snapshot.encode()).apply()
                saved = snapshot
                FleetWidget.refresh(this)
            }
            if (due.isNotEmpty()) continue
            val wait = fleet.nextDue()?.takeIf { open }?.let { (it - SystemClock.elapsedRealtime()).coerceAtLeast(0) }
            if (wait == null) wake.receive() else withTimeoutOrNull(wait) { wake.receive() }
        }
    }

    private suspend fun poll(api: Api): Poll = try {
        // No coroutine timeout: Api blocks inside withContext(IO), so one could only discard a
        // late reply. Api's own connect and read timeouts are the real limit.
        Poll.Done(api.agents(), api.queue())
    } catch (failure: CancellationException) {
        throw failure
    } catch (failure: ApiError) {
        Poll.Rejected(failure.status)
    } catch (_: Exception) {
        // Unreachable for now (Tailscale off, computer asleep): try again later.
        Poll.Unreachable
    }

    // A failed overview keeps the last known setting; only a 401 changes the poll it rode on.
    private suspend fun approval(api: Api): Result<Boolean> = try {
        Result.success(api.overview().approve)
    } catch (failure: CancellationException) {
        throw failure
    } catch (failure: Exception) {
        Result.failure(failure)
    }

    private class Polled(val server: Server, val poll: Poll, val askedOverview: Boolean, val approve: Boolean?)

    private fun appVisible() =
        ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)

    /**
     * Posts this round's notices. When the app lock or a computer's abilities change, the live
     * notices concerned come back in `show` and are posted over their own ids: the content (names,
     * buttons) is replaced in place, and setOnlyAlertOnce keeps that silent.
     */
    private fun notices(fleet: Fleet, abilities: Map<String, Abilities>) {
        val locked = Prefs.lock(this)
        val lockChanged = shownLocked != null && shownLocked != locked
        val stale = if (lockChanged) kept.mapTo(mutableSetOf()) { it.origin } else changedAbilities(shownAbilities, abilities)
        val manager = getSystemService(NotificationManager::class.java)
        // Redrawn only while still showing in its computer's group: a swiped-away notice stays
        // away, and the receiver's result line (same id, no group) keeps its place.
        val showing = if (stale.isEmpty() && !lockChanged) emptyMap() else
            runCatching { manager.activeNotifications }.getOrDefault(emptyArray()).associate { it.id to it.notification.group }
        val refresh = kept.filterTo(mutableSetOf()) { it.origin in stale && showing[noticeId(it)] == groupOf(it.origin) }
        val moreShowing = shownMore.keys.filterTo(mutableSetOf()) { showing[moreId(it)] == groupOf(it) }
        Prefs.load(this)
        val quietNow = Prefs.quietEnabled && isQuietHour(currentHourOfDay(), Prefs.quietStart, Prefs.quietEnd)
        val round = fleet.notices(
            before = kept,
            abilities = abilities,
            locked = locked,
            sdkBelow31 = Build.VERSION.SDK_INT < Build.VERSION_CODES.S,
            refresh = refresh,
            mutedWorkspaces = Prefs.mutedWorkspaces,
            mutedAgents = Prefs.mutedAgents,
            quietNow = quietNow,
        )
        if (lockChanged && locked) {
            // Names off the screen at once: cancelling is not rate limited, posting may be.
            refresh.forEach { manager.cancel(noticeId(it)) }
            moreShowing.forEach { manager.cancel(moreId(it)) }
        }
        round.cancel.forEach(manager::cancel)
        round.show.forEach { manager.notify(it.id, notification(it, locked)) }
        val labels = fleet.servers.associate { it.server.origin to it.server.label }
        (shownMore.keys - round.hidden.keys).forEach { manager.cancel(moreId(it)) }
        // Posted when its count changes, redrawn on a lock change only while still showing.
        round.hidden.forEach { (origin, count) ->
            if (shownMore[origin] != count || (lockChanged && origin in moreShowing)) {
                manager.notify(moreId(origin), more(origin, count, labels[origin].takeUnless { locked }))
            }
        }
        kept = round.kept
        shownAbilities = abilities
        shownLocked = locked
        shownMore = round.hidden
    }

    private fun notification(notice: Notice, locked: Boolean): Notification {
        val title = when {
            notice.title == null -> getString(R.string.alert_private)
            notice.kind == NoticeKind.BLOCKED -> getString(R.string.alert_blocked, notice.title)
            else -> getString(R.string.notice_proposal, notice.title)
        }
        val actions = notice.actions.map { action(notice, it) }
        val channelId = if (notice.kind == NoticeKind.BLOCKED) {
            NotificationContract.CHANNEL_BLOCKED
        } else {
            NotificationContract.CHANNEL_PROPOSALS
        }
        val builder = alertBuilder(title, notice.group, channelId).setSubText(notice.computer)
        notice.detail?.let(builder::setContentText)
        actions.forEach(builder::addAction)
        // A watch may not honour setAuthenticationRequired, so it gets no buttons while locked.
        if (!locked) builder.extend(Notification.WearableExtender().addActions(actions))
        return builder.build()
    }

    private fun action(notice: Notice, kind: NoticeAction): Notification.Action {
        val label = getString(
            when (kind) {
                NoticeAction.APPROVE -> R.string.approve
                NoticeAction.REJECT -> R.string.reject
                NoticeAction.REPLY -> R.string.notice_reply
                NoticeAction.OPEN -> R.string.open
            },
        )
        val icon = Icon.createWithResource(this, R.drawable.ic_notify)
        val builder = Notification.Action.Builder(icon, label, NotificationActions.pendingIntent(this, notice, kind))
        if (kind == NoticeAction.REPLY) {
            builder.addRemoteInput(RemoteInput.Builder(NotificationContract.REMOTE_INPUT_REPLY).setLabel(label).build())
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) builder.setAuthenticationRequired(notice.authRequired)
        return builder.build()
    }

    // `computer` is null with the app lock on: the line then names nothing.
    private fun more(origin: String, count: Int, computer: String?): Notification =
        alertBuilder(resources.getQuantityString(R.plurals.notice_more, count, count), groupOf(origin))
            .setSubText(computer)
            .build()

    /**
     * Every alert is VISIBILITY_PRIVATE with a generic public version: the lock screen shows
     * full content on many phones, and the app's lock does not reach it.
     */
    private fun alertBuilder(title: String, group: String?, channelId: String = NotificationContract.CHANNEL): Notification.Builder {
        val hidden = Notification.Builder(this, channelId)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle("OFA")
            .setContentText(getString(R.string.alert_private))
            .build()
        return Notification.Builder(this, channelId)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle(title)
            .setContentIntent(openApp())
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
            .setGroup(group)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(hidden)
    }

    /** Notices left by an older process: this one's `kept` starts empty and could never cancel them. */
    private fun clearStale() {
        val manager = getSystemService(NotificationManager::class.java)
        runCatching { manager.activeNotifications }.getOrDefault(emptyArray()).filter {
            it.id >= FIRST_NOTICE_ID || it.id in LEGACY_IDS || it.notification.group?.startsWith(NotificationContract.PREFIX) == true
        }.forEach { manager.cancel(it.tag, it.id) }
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
        val title = if (Prefs.lock(this)) getString(R.string.alert_private) else text
        getSystemService(NotificationManager::class.java).notify(ALERT_ID, alertBuilder(title, null).build())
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
                setColor(dotColor.toArgb())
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
            NotificationChannel(NotificationContract.CHANNEL, getString(R.string.alerts), NotificationManager.IMPORTANCE_HIGH),
        )
        manager.createNotificationChannel(
            NotificationChannel(NotificationContract.CHANNEL_BLOCKED, getString(R.string.channel_blocked), NotificationManager.IMPORTANCE_HIGH),
        )
        manager.createNotificationChannel(
            NotificationChannel(NotificationContract.CHANNEL_PROPOSALS, getString(R.string.channel_proposals), NotificationManager.IMPORTANCE_DEFAULT),
        )
    }

    companion object {
        private const val CHANNEL_STATUS = "bubble"
        private const val STATUS_ID = 1
        private const val ALERT_ID = 2
        // The blocked and waiting alerts of versions before per-item notices.
        private val LEGACY_IDS = setOf(4, 5)
        private val WATCHED_PREFS = listOf(Store.PREFS, Prefs.FILE)
        private const val TAP_SLOP = 12f

        /** False when the system would not start it, which some phones do under battery rules. */
        fun start(context: Context): Boolean =
            runCatching { context.startForegroundService(Intent(context, BubbleService::class.java)) }.isSuccess

        fun stop(context: Context) {
            context.stopService(Intent(context, BubbleService::class.java))
        }
    }
}
