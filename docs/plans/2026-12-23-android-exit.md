# Android: Exit (Thoát) closes the phone app

Status: plan reviewed 2026-12-23 (advisor round 1 + team-lead review folded in; no confirm dialog approved)
Path: full (stops a foreground service and the embedded Tailscale node; a new persisted flag that BootReceiver, the tile and the node read)
Branch: `feat/android-exit` (worktree `/home/thangvo/Documents/Project/OFA-f10-exit`)

User request (vi): "thêm nút thoát để đóng app, hiện tại app vẫn chạy nền".

## Goal and scope

An "Exit" action that ends everything the phone app keeps running after the user leaves, and keeps it
ended until the user opens OFA again. Source root below: `android/app/src/main/java/io/github/thangvofastboy/ofa/remote/` (written `remote/`).

Not in scope: changing what runs while the app is open; a widget "paused" look; killing the process.

### What keeps running today (full inventory)

| Thing | Where | Lifetime today | After Exit |
|---|---|---|---|
| `BubbleService` foreground service (special use): poll loop every `bgPollMs`, agent/question notifications, floating overlay bubble, ongoing "running" notification, screen on/off receiver, prefs listeners on `Store.PREFS` and `Prefs.FILE`, widget refresh, fleet snapshot | `remote/BubbleService.kt` (`sync`/`start`/`stop` 594-626), `START_STICKY` | Until alerts and bubble are both off or no computer is paired; Android restarts it after a low-memory kill | Stopped; not restarted |
| `BootReceiver`: BOOT_COMPLETED and MY_PACKAGE_REPLACED call `BubbleService.sync` | `remote/BootReceiver.kt` | Every reboot and app update | Nothing starts (via `sync`) |
| `MainActivity`: `LaunchedEffect(servers.size) { BubbleService.sync(...) }` | `remote/MainActivity.kt:181` | Every open | Resumes first, so opening OFA brings everything back |
| Quick settings tile: starts/stops `BubbleService` | `remote/OfaTileService.kt` | On user tap | Inactive while exited; turning it on resumes |
| Embedded Tailscale node (Go, `GoNode` on the `Tailnet.worker` executor) + its `ConnectivityManager` callback | `remote/Tailnet.kt` (`route` 175 calls `refresh` when not started; `ensureStarted` 235, `start` 287, `stop` 307, `stopped` 314) | Started lazily by any request that needs it; stopped only by logout or switch-off | Stopped, and refused to start again while exited |
| System chat bubble (notification id 3) hosting `ChatActivity` (`documentLaunchMode="always"`, `allowEmbedded`) | `remote/ChatBubble.kt`, manifest 65-72 | Until dismissed | Notification cancelled, its tasks finished |
| Posted notifications: agent alerts with reply/approve actions, Tailscale re-login notice, ongoing status | `remote/Notifier.kt`, `remote/NotificationActions.kt`, `remote/Tailnet.kt:379` | Until dismissed; an action runs `NotificationActions`, whose request can start the node | All of OFA's notifications cancelled |
| Home feed (SSE), chat poll, terminal stream, outbox flush (`Terminal.kt:580`) | `remote/Home.kt:307,494`, `repeatOnLifecycle(RESUMED)` | Only while resumed | Ends with the activity |
| Activity-scoped work: `rememberCoroutineScope`, Home's `work` scope, `NetworkReconnectEffect` callback (`remote/NetworkWatch.kt:92`, unregistered on dispose), TTS engine (`remote/Speak.kt:389`, `shutdown` on dispose) | many screens | Until the activity is destroyed | Ended by finishing the tasks |
| `ApiPool`: process-wide cache of `Api` objects and per-server caches, no threads | `remote/ApiPool.kt` | Process lifetime | Left as is (memory only; reused if the process survives to the next open) |
| Home-screen widgets, `updatePeriodMillis="0"`, read the on-disk snapshot only | `remote/widget/` | Refreshed by `BubbleService` and `MainActivity.onStop` | Show the last snapshot until OFA opens; a tap opens `MainActivity` and resumes |

Not found anywhere: WorkManager, JobScheduler, AlarmManager, periodic widget updates, `GlobalScope`, other
services. `OfaApp.onCreate` only calls `Tailnet.attach` (no start). Notification channels are definitions only.

Outbox finding: queued prompts are saved in the `outbox` preferences and flushed only from `Terminal.kt:580`,
which runs only while the app is resumed. Exit loses nothing that leaving the app does not already lose:
prompts stay on disk and send when OFA opens again (dropped after `OUTBOX_MAX_AGE_MS`, 24 h, as today). So
Exit has no confirm (Open question 1; the lead decides).

## Expected behaviour

- Settings, bottom of the Security group under "Reset to defaults" (shows in "All" and "Security"): button
  "Exit OFA" / "Thoát OFA", hint "Stops background alerts, the bubble and the Tailscale connection until you
  open OFA again." / "Dừng thông báo nền, bong bóng và kết nối Tailscale cho tới khi bạn mở lại OFA."
- Home overflow menu (`Home.kt:942`, after "Forget"): item "Exit" / "Thoát".
- Ongoing "OFA is running" notification (`BubbleService.enterForeground`): action "Exit" / "Thoát".
- On Exit, immediately, no dialog, in this order on the main thread:
  1. exited flag set (`commit()`, so a reboot right after cannot miss it), always first;
  2. `BubbleService.stop`;
  3. `Tailnet.shutdown()`;
  4. `NotificationManagerCompat.from(context).cancelAll()` (alerts, chat bubble, re-login notice, status);
  5. every task in `ActivityManager.appTasks` finished and removed from Recents.
  Steps 2-4 each run in `runCatching`, so step 5 always runs;
  6. toast "OFA closed. Agent notifications are paused until you open it again." / "Đã thoát OFA. Thông báo
     agent tạm dừng tới khi bạn mở lại."
- While exited: reboot or app update starts nothing; the node refuses to start; the tile shows inactive.
- What restarts when:

  | Entry | Clears the flag and resumes |
  |---|---|
  | `MainActivity.onCreate` (launcher, widget, shortcut, `openApp` intent) | yes |
  | `ShareActivity.onCreate`, new share (`savedInstanceState == null`) | yes |
  | `ShareActivity.onCreate`, restored by the system (`savedInstanceState != null`) while exited | no: finishes at once |
  | `ChatActivity.onCreate` | yes |
  | Tile turned on | yes |
  | BOOT_COMPLETED, MY_PACKAGE_REPLACED | no (`sync` stops) |
  | `BubbleService` sticky restart after a kill | no: enters the foreground, then stops itself |
  | `NotificationActions` | not reachable: every notification was cancelled, and nothing posts while exited |

- No `exitProcess`: Android reaps the empty cached process. Killing would race `GoNode.stop` on the
  worker, pending `SharedPreferences.apply` writes and a `NotificationActions` `goAsync`.

## Design

New file `remote/AppExit.kt` (~70 lines):

```kotlin
/** What [BubbleService.sync] does. Exited wins over every setting. */
internal enum class BackgroundPlan { Stop, Start, AskStore }

internal fun backgroundPlan(exited: Boolean, wantOverlay: Boolean, wantAlerts: Boolean, hasComputers: Boolean?): BackgroundPlan

object AppExit {
    fun exited(context: Context): Boolean   // own prefs file "app_exit", key "exited", default false
    fun resume(context: Context)            // no-op unless exited; else remove the key, then BubbleService.sync(app)
    fun exit(context: Context)              // the sequence above, main thread, any Context
}
```

- Own preferences file `app_exit`, not `Prefs.FILE`: `BubbleService` listens on `Prefs.FILE` and would wake
  its loop on every write. Backups exclude all shared preferences already (`res/xml/data_extraction_rules.xml`).
- `BubbleService.sync` becomes a `when (backgroundPlan(...))`; the `AskStore` branch re-checks `AppExit.exited`
  on the main thread before `start`, so an in-flight store read cannot restart it after Exit.
  `BubbleService.start` stays unconditional (direct callers are the tile and Settings toggles, both explicit).
- Posting is gated at the post sites, not only in the loop: `Notifier.post` (so `postIfFresh` too) returns
  without posting while exited; `NotificationActions.post` cancels the id instead; `Tailnet.noticeRelogin`
  returns. A wake or a reply in flight across Exit therefore cannot put a notification back.
- `BubbleService.onCreate` and `onStartCommand`: after `enterForeground` (the foreground-start contract still
  holds), `if (AppExit.exited(this))` stop itself (`START_NOT_STICKY`). Covers a sticky restart after a kill.
- Notification Exit action requires the unlock (`setAuthenticationRequired` on Android 12+; below, the receiver
  ignores it while the device is locked), so whoever holds a locked phone cannot pause the alerts. It is a broadcast `PendingIntent` (`FLAG_IMMUTABLE`) to the existing non-exported
  `NotificationActions` receiver with action `AppExit.ACTION`; `onReceive` handles it first and calls
  `AppExit.exit(context.applicationContext)`.
- Tailscale guard: one pure `internal fun nodeAllowed(enabled: Boolean, loggedIn: Boolean, exited: Boolean)`
  replaces the three `enabled && loggedIn` checks (`active` 167, `ensureStarted` 237, `start` 291), so `route`
  answers Direct and nothing starts the node while exited. `Tailnet.shutdown() = worker.execute { stop() }`.
  Tailnet reads the flag through `AppExit.exited(app)`.
- `appTasks` returns only tasks rooted in OFA: a `ShareActivity` opened from another app's share sheet can sit
  in that app's task. `ShareActivity.onCreate`: `if (savedInstanceState != null && AppExit.exited(this)) { finish(); return }`
  before resume, so a restore by the system never counts as opening OFA. `ShareActivity.onResume`:
  `if (AppExit.exited(this)) finish()`, so a live stale one closes when the user returns to it.
- `MainActivity`, `ShareActivity`, `ChatActivity` `onCreate`: `AppExit.resume(this)` before `setContent`.
- `OfaTileService.updateTileState`: active only when not exited; the turn-on path calls `AppExit.resume` before
  `BubbleService.start`.

## Risks

- Exit during an in-flight send or upload cancels it, as leaving the app (activity destroyed) does today; the
  outbox's fate rules apply.
- Users who exit stop getting agent notifications; stated in the hint and the toast.
- Android 14+ freezes cached apps, and the process may be killed while `GoNode.stop` runs on the worker. Nothing
  is lost: the node's state is on disk (`files/tailscale/`), Start and Stop are serialized by a mutex
  (`android/tailnet/tailnet.go:53,157`), and the next start reads the state back.
- A share into OFA after Exit resumes everything, including the service. Intended: the user opened OFA.
- Stored data: one new preferences file with one boolean; old installs read `false`.
- Kotlin files are outside `just check-file-size`; `Home.kt` (1319 lines) gets ~5 lines only.

## Testing

- New `android/app/src/test/java/io/github/thangvofastboy/ofa/remote/AppExitTest.kt` (pure):
  `backgroundPlan` table: exited -> Stop for every combination of the other inputs; not exited and neither
  wanted -> Stop; wanted with `hasComputers` true/false/null -> Start/Stop/AskStore. This covers boot, update and
  the sync after an open.
- Same file (not `TailnetRouteTest.kt`, which another branch edits): `nodeAllowed` table, exited -> false
  whatever `enabled` and `loggedIn` are.
- Not unit-testable without an Android `SharedPreferences` (no Robolectric in the project): `resume` and the
  entry-point table. Checked by hand.
- Gate: `cd android && ./gradlew compileDebugKotlin testDebugUnitTest` green; `git diff --check`.
- Manual on device (APK): Exit from each of the three places; overlay, status notification and alerts vanish;
  Recents empty; `adb shell dumpsys activity services io.github.thangvofastboy.ofa` shows no `BubbleService`;
  reboot -> nothing starts, tile inactive; share text into OFA -> resumes; open OFA -> monitor returns; tile
  turn-on while exited -> bubble runs and the next reboot restarts it; Exit while a share sheet's
  `ShareActivity` sits in another app -> it closes on return.

## Open questions (with defaults)

1. Confirm before Exit when prompts are queued? Decided (team-lead 2026-12-23): no confirm; they persist and
   send on the next open.
2. `exitProcess` after the node stops? Default: no (reasons above).

## Phases

| Task | Files | Work | Done when (gate: `cd android && ./gradlew --offline testDebugUnitTest -q && ./gradlew --offline lintDebug -q`) | Difficulty / severity | Worker | Reviewer |
|---|---|---|---|---|---|---|
| P1.T1 (Base: 53e8b3c8) | `remote/AppExit.kt` (new), `remote/BubbleService.kt`, `remote/Tailnet.kt`, `remote/MainActivity.kt`, `remote/Share.kt`, `remote/ChatBubble.kt`, `remote/OfaTileService.kt`, `remote/Notifier.kt`, `remote/NotificationActions.kt`, `remote/BootReceiver.kt` (doc comment), `res/values{,-vi}/strings.xml` (notification action, toast), test `AppExitTest.kt` | Tests first (red). Flag, `backgroundPlan` in `sync`, post-site gates, service start guard, exit sequence, notification Exit action, `nodeAllowed` + `shutdown`, resume in three activities, ShareActivity stale guard, tile | `./gradlew compileDebugKotlin testDebugUnitTest` green; `grep -rn exitProcess remote/` empty | new logic / critical (foreground service, process lifecycle, network node, persisted flag) | opus, high | opus, high + advisor |
| P2.T1 (Base: 53e8b3c8, after P1 uncommitted) | `remote/SettingsSheet.kt`, `remote/Home.kt`, `res/values{,-vi}/strings.xml` | Settings button + hint under Reset, overflow item after Forget; both call `AppExit.exit(context)` | same gradle command green; new string names present in both locales | pattern / normal | sonnet, medium | opus, medium |

P2 depends on P1 (`AppExit.exit`); both touch `strings.xml`, so they run in order.

Status 2026-12-23: P1.T1 and P2.T1 implemented; the advisor read parts of the diff, the opus reviews in the table are
pending with the lead. Gates green on the uncommitted tree: `./gradlew --offline testDebugUnitTest -q` exit 0
(AppExitTest 4/4), `./gradlew --offline lintDebug -q` exit 0 (28 findings, none on lines this change added; lint
not run on the base), `git diff --check` clean. Device checks in Testing not run. Not committed.
