# Performance audit: speed, smoothness, battery, resources

Dispatch row 10. Read-only audit of `develop`: nothing was built, run or
profiled. Costs are wakeup or request rates taken from the code, not
measurements. "Read" means the behaviour was seen in the code; "inferred" means
it needs a profile to confirm.

Paths: `O/` is `crates/ofa/src/`, `A/` is
`android/app/src/main/java/io/github/thangvofastboy/ofa/remote/`.

Ranking: always-on first, then frequency and whether it hits the UI thread or
the radio, then feature-gated, then small ones. "Small" is one or two files.

## Ranked findings

### 1. PC: the window loop wakes the UI thread all the time (larger)

- `O/window/construct.rs:51`, `O/power.rs:72-86`, `O/window.rs:541`.
- `tick` runs about 50 `poll_*`/`update_*` steps every 16 ms (Balanced), 8 ms
  (Performance) or 50 ms (Saver), per window, even when nothing happened.
- `active` is window focus (`O/window/construct.rs:145`), not visibility. An
  unfocused, minimised or fully covered window still ticks 20 times a second.
- Cost: about 62 UI wakeups/s per focused window, 125 in Performance. No redraw
  unless something calls `notify`. Read.
- Fix: keep the fast tick while input, surface updates or a worker are pending,
  and back off (for example to 100-250 ms) after a quiet period. Longer term,
  have workers signal the UI. Start by logging which steps need the fast rate.
- Risk: high. Terminal frames and many poll steps depend on this tick. An
  unfocused but visible terminal is already at 20 Hz and must not get slower.
  Keep the ordered drain and coalesced mailbox (AGENTS "GPUI Rules").

### 2. PC: every host connection polls 100 times a second (small)

- `crates/herdr-client/src/limits.rs:8` (`POLL` 10 ms),
  `crates/herdr-client/src/session.rs:345-352`,
  `crates/herdr-client/src/queue.rs:60`.
- The socket worker already waits on both the socket and a command wake pipe
  (Unix), but always with a 10 ms timeout, so it wakes when nothing happens.
- Each pass checks `stop`, request and image timeouts, the liveness flag and
  the health ping (`session.rs:220-263`).
- Cost: about 100 thread wakeups/s per connection, whether or not the window is
  visible. Read for Unix; that SSH and parked group connections use the same
  loop is inferred from `connect.rs:118`. The Windows wait was not checked.
- Fix: when idle (no partial frame, queued command or image), wait until the
  next real deadline (request timeout, health ping), capped at for example
  500 ms.
- Risk: medium. `HandleInner::drop` (`handle.rs:41-45`) and `connect.rs:159`
  set `stop` without an explicit wake there, so add one or keep a short cap.
  Liveness requests must wake the loop too, and health and request timeouts
  must keep their precision. Keep the FIFO order,
  bounded batches and partial-frame handling (AGENTS "Protocol And Safety").

### 3. Android: the Tailscale node never idles outside Saver (small)

- `A/Tailnet.kt:145-156` (`idleStopDue`), `A/Tailnet.kt:483-486`,
  `A/Tailnet.kt:182` (`lanWakes`), `A/Tailnet.kt:341`.
- The node exists only when the built-in tailnet is enabled and logged in
  (`nodeAllowed`, `A/Tailnet.kt:74`), and it starts on first use.
- Only Saver schedules an idle stop. In Balanced and Performance the node stays
  up for as long as the process lives. With alerts or the bubble on, the
  foreground service keeps it alive, including with the screen off and no
  polling. A LAN request also starts the node in these modes.
- Cost: continuous WireGuard/DERP keepalive radio traffic. Read for the
  lifecycle; the battery size is inferred.
- Fix: in Balanced, also idle-stop when the screen is off and "notify with
  screen off" is off. Stop, or do not start, the node for a LAN-only fleet.
- Risk: medium. The first request after a stop waits for a cold node
  (notification actions, widgets), and a pending login must not be dropped.

| Mode | App visible | Hidden, screen on | Screen off | After Exit |
| --- | --- | --- | --- | --- |
| Saver | up | stops 45 s after last request; job every 15 min | same | stopped |
| Balanced | up | up; service polls every 120 s | up; polls only with screen-off alerts | stopped |
| Performance | up | up; polls every 15-60 s | up; polls only with screen-off alerts | stopped |

### 4. PC: an open phone terminal keeps the UI thread on the 10 ms tick (small)

- `O/remote/stream.rs:42-47`, `O/remote/stream.rs:169`,
  `O/remote/pump.rs:215`, `O/remote/pump.rs:57-63`, `O/remote/pump.rs:814-825`.
- The feed asks for the screen every 80 ms. Each ask is a UI-thread job, and 80
  ms is shorter than `BUSY_FOR` (300 ms), so the UI thread stays on the 10 ms
  tick for as long as a phone shows a terminal, even if nothing changes. The
  comment at `pump.rs:58-61` intends the opposite.
- Cost: about 100 UI wakeups/s and 12.5 screen jobs/s on the PC. The phone
  receives a frame only when the revision changes, and an unchanged ask only
  hashes the colours and formats a revision (`O/remote/screen.rs:66`). Read.
- Fix: stretch the stream tick (for example to 250-500 ms) after several
  unchanged revisions, resetting on input or change. Do not let `Screen` jobs
  count towards `last_job`.
- Risk: low to medium. Too long a tick makes new output appear late on the
  phone.

### 5. PC: always-on helper loops wake even when unused (small each)

- `O/sound.rs:269`: `recv_timeout(50 ms)`, 20 wakeups/s.
- `O/remote/pump.rs:57`: 10/s whenever remote control is on, no phone needed.
- `O/remote/http.rs:44,600`: non-blocking accept with a 100 ms sleep, 10/s.
- `O/control/server.rs:337-343`: 4/s idle. Each pass runs `events::record`
  (`O/control/server/events.rs:182`), which rebuilds maps of all windows,
  hosts and tabs even if no CLI ever connected.
- Cost: about 45 wakeups/s in total on top of items 1 and 2. Read.
- Fix: block on `recv()` for sound and send a message for reload and stop;
  await a channel in the pump; block on accept with a shutdown wake; record
  events only after a client has used the event commands.
- Risk: low to medium. Shutdown must still end each thread, and event
  subscribers need their baseline.

### 6. Android: AI pick spinner animates while idle (small)

- `A/CleanupVisuals.kt:179-199`.
- `rememberInfiniteTransition` and `animateFloat` are created always; the value
  is used only when `aiBusy`.
- Cost: a frame callback every vsync (60-120/s) for as long as the clean up
  list is on screen. Read; an infinite transition runs whether or not its value
  is read.
- Fix: move the transition into an `if (aiBusy)` composable.
- Risk: very low.

### 7. Android and PC: health updates about every 2 s (small)

- `O/remote/health.rs:19` (`MAX_AGE` 2 s), `O/remote/stream.rs:161`,
  `A/Settings.kt:26` (`showHealth` on by default), `A/Home.kt:461-464`,
  `A/Home.kt:1037`, `A/Home.kt:1156`.
- CPU and memory readings nearly always differ, so each sample is sent,
  appended to history, written to `ApiPool` and recomposes the readers.
- Cost: one radio packet and recomposition about every 2 s while Home is
  resumed. Read for the rate; recomposition width is inferred.
- Fix: ask for health only on screens that show it, or sample every 5-10 s for
  the feed.
- Risk: low. The graphs become coarser.

### 8. PC: config and state polling continues with no window in front (small)

- `O/company/active.rs:170` with `:88-99`: every 1 s reads the companies
  directory and fingerprints each file.
- `O/company/alerts.rs:29`: a check every 3 s on the UI thread, always; only
  the ledger read depends on a company with agents.
- `O/autopilot/runner.rs:34`, `O/tasks/worker.rs:25`: every 2 s;
  `observe` walks every window's agents.
- `O/sidebar/sub_agents.rs:554`: every 1 s (reads are gated by foreground).
- Cost: a few wakeups/s and a directory scan each second. Read.
- Fix: scale the company watch with `power::scale_unseen`, as system load and
  listening ports already do.
- Risk: low for the watch. Do not slow autopilot or task passes without
  checking how late a run may then start.

### 9. PC: per-tick allocations in the window loop (small)

- `O/window.rs:567-577` clones the focused pane, workspace and tab ids twice
  per tick. `O/browser/view.rs:296-320` collects a `HashSet` of tab ids.
  `O/browser/groups_view.rs:83-86` with `O/browser/groups.rs:187` builds a
  `SavedLayout` per layout to compare it. `O/window/status_bar.rs:288` rebuilds
  the keep-awake work list.
- Cost: small allocations 62 times a second. Read; impact inferred to be minor.
- Fix: compare borrowed values; run these only when the snapshot or layout
  revision changed.
- Risk: low. A missed revision would leave state stale.

### 10. PC: Power saver does not stop repeating animations (small)

- `O/power.rs:159`; the only caller of `effects()` is `O/window/input.rs:95`.
- Repeating animations such as `O/progress.rs:25-50` and
  `O/sidebar/row.rs:309` redraw at full frame rate in Saver too.
- Cost: vsync redraws only while a loader or progress bar is visible. The ones
  found belong to an operation in progress (teleport, clean up, update,
  dependency install, removal, daemon start); none is tied to an agent working.
  Read for the gate; lifetimes inferred from the callers, not every condition.
- Fix: draw a static state when `effects()` is false.
- Risk: low.

### 11. Android: tailnet device list polls every 3 s (small)

- `A/TailnetDevices.kt:117-122`, gated by `STARTED` and a running node.
- Cost: one local node status read every 3 s while that settings page shows.
  Read.
- Fix: 10 s plus the existing manual refresh.
- Risk: very low.

## Checked and found fine

- Home live feed, chat poll (1.5/4 s), agent grid, sub-agent rows and clean up
  polls stop outside `RESUMED`; agent tasks, health, pull request and monitor
  polls stop outside `STARTED`.
- `BubbleService` sleeps until the next computer is due, and waits for a wake
  with the screen off unless screen-off alerts are on.
- `Api.kt` requests and the feed run on `Dispatchers.IO`.
- Terminal frames: `screen` is read inside the `terminalContent` lambda
  (`A/Home.kt:864`) and through `derivedStateOf` (`A/Home.kt:547`), so a frame
  should not recompose all of `HomeScreen` (inferred). Kotlin 2.4.21 has strong
  skipping by default.
- PC git status and probes, IDE tree, Claude status and Argo CD, Kubernetes,
  Grafana and security refreshes are gated on focus. Agent peek (64 entries),
  contrast and git probe caches are bounded.
- No file or process call was found in the direct bodies of the window tick
  steps, `sync_backdrop`, `tick_chrome`, `sync_device_themes` or
  `autopilot::sync::wanted` (text search).

## Not audited

- Functions called by those tick and render steps were not followed, so
  blocking I/O deeper down is not ruled out.
- `render` bodies were only searched and partly read, not profiled; heavy
  clones in the sidebar row builders are not ruled out.
- `mpsc::channel()` sites (about 18) were not all classified. Those seen are
  per operation, except the preferences saver (`O/preferences.rs:165`).
- `ReplyWorker.pending` blocks; its callers' threads were not traced.

## Suggested order

Quick wins: 6, 4, 2, 5, 8. Then 3 (needs a device test per mode). Then profile
the PC in release mode before changing item 1.


## Status 2026-12-27

- Android items 3, 6, 7 (Android half) and 11: merged dd61248e.
- PC items 2, 4, 5 (sound, pump, control events), 8 and 10: merged 6b1e0402.
- Deferred on purpose: the http accept loop in item 5. A blocking accept needs a listener-plus-wake poll split by cfg(unix)/cfg(windows), every site that sets `stop` must also wake it, and a self-connect wake fails when the bound tailnet IP disappears. The control server's 4/s timer also remains.
- Item 1 (window loop backoff) waits for release-mode profiling.
