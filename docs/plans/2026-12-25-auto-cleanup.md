Status: plan reviewed 2026-12-26
Path: full (deletes user data without a dialog; AGENTS.md exception; stored state; protocol fields; phone routes)
Depends on: docs/plans/2026-12-25-cleanup-remote-hosts.md (its v1, tasks R1.T1-R3.T5, including the
drawer wiring of R3.T5) for SSH auto runs only (P6)

# Clean up: background runs, auto-delete after a scan, scheduled auto clean up

User decisions (2026-12-25, dispatch row 17):
- Auto delete may remove what the AI pick selects among safe items: caches, rebuildable build
  artifacts, user logs, merged clean worktrees, plus dangling Docker images and the Docker build
  cache. Never volumes, containers, root/system items, open checkouts.
- Runs for this machine and SSH hosts (on hosts, the remote plan's v1 scope only).
- Phone (question 7, decided): the phone may turn automatic clean up on and off, change the
  interval, start a run now, see status and history, and cancel a run. The first time a scope is
  turned on from the phone, it confirms on the phone.
- User decision 2026-12-26 (the remote plan's open question 1): the phone never causes deletion
  on an SSH device. SSH auto runs are turned on only at the computer; the phone may turn them off,
  and its run-now covers this machine only. No extra AGENTS.md exception beyond the one below.
- Junk process clean up (dispatch row 18) shares the scheduler, the history and the lock; it gets
  its own AGENTS.md exception.

## Goals
- (a) Toggle "After a scan, pick with AI and delete automatically", for scans the user starts in the
  drawer only.
- (b) Closing the drawer, Escape, another drawer, or switching host does not stop a scan or removal;
  it keeps running hidden. Explicit Stop cancels. A run ending while hidden: in-app toast, and a
  desktop notification when notifications are on.
- (c) Scheduled auto clean up: Off / Daily / Every 3 days / Weekly / Custom hours, for this machine
  and SSH hosts, with a dry-run countdown notification, bounded history, one run at a time shared
  with manual runs and across OFA processes.
- (d) Phone control of (a) and (c) as decided above.

## Non-goals
- A run surviving app quit or its window closing (last window closing quits, which cancels). A
  history record still pending at quit is lost; `tracing` logs it.
- Auto-deleting anything outside the allowed set, including root/Polkit groups and `sudo` on hosts.
- `ofa` turning auto on or starting an auto run (`ofa cleanup auto` is read-only).
- Wall-clock schedules; intervals count from the last attempt.
- Windows: removal is Unix-only today; settings say "not supported on this platform".

## Findings (code today)
- Scan `cleanup::scan` (`cleanup/scan.rs:209`) runs via `background_run::start` under `static SCAN:
  Slot` (`window/cleanup_drawer.rs:46`); `Input::new` needs the live snapshot and `menu.pr_cache`
  (UI thread). `menu.pr_cache` is scoped to the selected endpoint's epoch, generation and boot
  (`pull_request/cache.rs:51-61`); its key `Input` carries no origin.
- `scan_cleanup` refuses unless `pr_origin()` is `Origin::Local` (`cleanup_drawer.rs:262-273`), which
  means endpoint 0 with `local_daemon_peer` (`menu/pr.rs:15-21`). `open_cleanup_drawer` closes the
  Claude drawer and the orchestrator popup (`:254-259`); `show_cleanup_drawer` takes focus and
  replaces any holder (`:378-393`).
- Removal `cleanup::remove` (`cleanup/remove.rs`, `remove/local.rs`) under the same slot; worktrees
  then go through the window's daemon (`removal.rs:347 follow_worktrees`); `start_cleanup_from`
  (`removal.rs:209-219`), `send_cleanup_removal` (`merged_cleanup.rs:517-523`) and `phone_items`
  (`phone.rs:378-389`) all read `self.pr_origin()` and `self.live`, the selected endpoint's. The
  boot id check in `verdict` (`cleanup/remove/selection.rs:174`) protects worktrees only.
- Lifetime: `Canceller` (`cleanup_drawer.rs:142-148`) cancels on Drop; `Scan::Running` and every
  `Removal` own one. `close_cleanup_drawer` (`:432-437`) calls `let_go()`, which itself sets the
  cancel flag (`removal.rs:712-722`) and refuses during a root command.
- Close/replace paths: `close_cleanup_drawer`, `cleanup_drawer_escape`, `show_cleanup_drawer`
  replacement, `claude_drawer.rs:361`, `orchestrator/tab.rs:235`, `endpoint.rs:670` (host switch),
  window close; `scan_cleanup`'s `NotLocal` and `Busy` branches (`:271`, `:367-369`); rescans at
  `removal.rs:304`, `removal.rs:597`; rescan buttons at `cleanup_drawer.rs:746`, `:893`. Readers of
  `is_some()`: `toggle_cleanup_drawer` (`:245`), `control_open_cleanup` (`control.rs:24`),
  `cached.rs:59`, `cached.rs:69`.
- `Slot` has no claim API; its field is private (`background_run.rs:30-41`). `Failure::Busy` says
  "Close this and try again" (`cleanup_drawer.rs:81`).
- AI pick `cleanup/ai_pick.rs` `pick`: Claude when the company assistant is on, else `rule_pick`;
  candidates come from `ai_candidates` (`window/cleanup_drawer/pick.rs:358-394`), whose `safe_auto`
  is `is_safe_auto` (`ai_pick.rs:45-60`). `is_safe_auto` allows `Target::System` non-sweep entries
  (root) and `Home` entries only when `entry.ticked`; logs are never ticked by design
  (`home/table.rs:182-189`), so no pick can ever choose a log today.
- Docker offers dangling images, stopped containers, dangling volumes, build cache, running units
  (`cleanup/docker.rs`). "Unused images" = dangling images.
- Phone: `Removal::Pending` + `PHONE_DELAY_SECS=10`; `phone_cleanup_cancel` stops only a pending
  countdown whose scan matches, only under `confirm_on_phone` (`phone.rs:320-352`). Routes in
  `remote/cleanup.rs`: `confirm_gate` (`:256-269`, `confirm_on_phone` then the secret through
  `terminal_gate`, `remote/api.rs:849`), `Cooldowns { open, remove }` with a 30 s `COOLDOWN`
  (`:28`, `:96`). Phone calls act on the first window (`remote/desk.rs:691-695`).
- Notifications: `window/system_notifications.rs:121 post_company_alert` (window-independent,
  honours `notifications.delivery()`); `HerdrWindow::background_toast` (`window/update_chip.rs:184`).
  App loops `company::install_alerts`, `routines/scheduler.rs` (which already avoids firing what
  "another process" recorded), only for `LaunchMode::Normal` (`app.rs:452`).
- State files: `preferences::state_dir()` + `state_file::{read, write}` (bounded, atomic, 0600).
- Config `[cleanup]` in `config/cleanup.rs` (`deny_unknown_fields`); writes via `Config::set_key`
  (`config/edit.rs:75`); `ofa config set` parses any TOML value including inline tables
  (`config/edit.rs:19-25`), so `ofa config set cleanup '{auto_every_hours=24}'` sets the whole table.
- `power.rs` (159 lines, power profiles) and `power/tests.rs` exist; no battery detection.
- File sizes: `window/cleanup_drawer.rs` 944, `removal.rs` 731, `cleanup/overview.rs` 722,
  `window/cleanup_drawer/rows.rs` 682.
- Endpoints have a stable `Endpoint.id: String` (`endpoint.rs:136-137`), resolved to an index with
  `position(|e| e.id == id)` (`endpoint.rs:612`, `dispatch/hosts.rs:124`); `endpoint_snapshot`
  takes an index (`dispatch/hosts.rs:46-57`).

## Design

### 0. Split first
Move the group rendering of `window/cleanup_drawer.rs` (from `:494`) into
`window/cleanup_drawer/group_view.rs` as its own refactor, before P1. New code of this plan goes in
new files (`background.rs`, `scheduled.rs`, `revalidate.rs`, `auto.rs` under `window/cleanup_drawer/`),
never into `removal.rs`, `cleanup/overview.rs` or `rows.rs` beyond small hooks.

### 1. Background runs (b): the drawer becomes a hideable run holder
- New `visible: bool` on the holder. `close_cleanup_drawer` becomes `hide_or_close`, which decides
  **before** calling `let_go()` (that call sets the cancel flag): while anything runs
  (`Scan::Running`, `Removal::{Running, Worktrees}`, an auto run's scan or pick) set
  `visible = false`, clear `confirming`, keep the cancel handles; otherwise `let_go()` and drop as
  today. Closing during a root command now hides instead of refusing (nothing is cancelled; Stop
  stays refused then). A countdown (`Removal::Pending` of any requester) is not yet a removal:
  closing it (Close button, Escape, the right-bar toggle) cancels the countdown, then closes
  (decision "countdown close = no"). Another drawer or a host switch during a countdown hides it
  instead; the countdown goes on, pinned (section 2), with Cancel on the chip.
- Every path that would replace the holder re-shows a hidden busy holder instead, never drops it
  (dropping fires `Canceller::drop`): `open_cleanup_drawer`, `scan_cleanup`'s `NotLocal` and `Busy`
  branches, the rescans at `removal.rs:304`/`:597`, the rescan buttons, `claude_drawer.rs:361`,
  `orchestrator/tab.rs:235` and the host switch at `endpoint.rs:670` hide it.
- Readers key off `visible`: rendering (`render.rs:915`), the right-bar state, Escape focus,
  `toggle_cleanup_drawer`, `control_open_cleanup` (a hidden holder is re-shown and reported as
  opened, not `already_open`, so `ofa cleanup open` and the phone's `open` keep their cooldown
  slot; only a visible holder is `already_open`), `cached.rs:59`/`:69`.
- A hidden holder whose user scan finished with nothing running is kept, so reopening shows the
  report; the next open re-shows it. A hidden holder of an auto run is dropped once its record is
  queued.
- Stop button in the drawer and on the chip (refused during a root command, like `let_go`).
- Status-bar chip "Cleaning up 3/12" (or "Cleaning up on <host> 3/12") while hidden and busy; click
  re-shows.
- Settling while hidden: no follow-up rescan; keep `summary`; `background_toast`; desktop
  notification via new `post_cleanup_done` (tag `cleanup:<window-id>`, click re-shows). A finished
  hidden scan toasts "Scan finished: N items, X"; nothing ticked or deleted unless (a) applies.
- **One run at a time** (`RunClaim`): new `Slot::claim(&'static self) -> Option<Claim>` in
  `background_run.rs`, a guard that releases on drop, over a new `static CLEANUP_RUN: Slot`. `SCAN`
  stays for thread exclusivity. Hand-off rules:
  - a manual run claims at scan start and releases when the scan settles (looking at a report
    blocks nothing), then claims again when removal is confirmed (desktop, phone or countdown end);
  - the run's own rescan after removal takes the claim over (moved into the new `Scan::Running`),
    so it never refuses itself with `Busy`;
  - when a holder is replaced, the claim moves to the new holder with `summary` and `run_space`;
  - an auto run holds it from scan start through pick, countdown, removal and worktrees.
  Another window refused while a run holds the claim gets "Clean up is running in window <title>"
  (from the app-global run state below), not "Close this and try again".
- **App-global run state** (`housekeeping/run.rs`): `static ACTIVE: Mutex<Option<ActiveRun>>` with
  `ActiveRun { id: RunId, kind, trigger, window: WindowId, pin, phase, cancel: Arc<AtomicBool>,
  countdown_until }`, and `static PENDING: Mutex<Vec<Record>>` bounded to 20 records (the oldest
  dropped with a `tracing::warn!`). The holder's claim guard updates
  `ACTIVE`; its `Drop` only sets `cancel` and, for an auto run that has not settled yet, pushes a
  `Cancelled` record to `PENDING` (no I/O in `Drop`). A settled auto run already queued its own
  record, and manual runs are not recorded, so neither pushes anything on drop. The phone, `ofa cleanup auto` and the scheduler read this state, so which window runs a
  job does not matter to them.

### 2. Pin every run to its endpoint (B4)
- A run records `RunPin { endpoint_id: String, origin: pull_request::Origin, boot_id }` at scan
  start, defined once in `cleanup/pin.rs` and shared with the remote plan (whichever lands first
  adds it; normally P1.T3). No new location enum: `Origin` already says local or SSH target
  (AGENTS.md: no mirror enums).
- Every guard (`start_cleanup_from`, `send_cleanup_removal`, `revalidate`, the countdown end)
  resolves `endpoint_id` to an index with `position`, reads `endpoint_snapshot(index)`, and refuses
  the whole step with `Changed` when the endpoint is gone, disconnected, its target no longer
  matches `origin`, or its `boot_id` changed (local or SSH: pane cwds come from that snapshot). Pane cwds always come from that pinned
  snapshot, never from `self.live` of whatever is selected.
- Worktrees are offered only when the scan ran while the pinned endpoint was the selected one
  (`pr_cache` is the selected endpoint's), and removed only while it still is. Otherwise they are
  skipped and reported: "Worktrees skipped: the window shows another device".
- Note: a scheduled hidden scan bumps `latest_scan_id` (`phone.rs:73`), which invalidates a phone's
  pending pick in another window. Acceptable; the phone shows "changed" and rescans.

### 3. Auto guardrail `cleanup/auto.rs` (new, pure)
- `allowed(target, open) = (is_safe_auto(target, open) || auto_only(target, open)) && !excluded(target)`.
  - `auto_only`: `Home(e)` with `e.kind == ItemKind::UserLog` and `!open`: the explicit auto-only
    allowance for logs (decision 1). `is_safe_auto` is **not** changed, so the drawer's and the
    phone's own AI pick are unchanged.
  - `excluded`: every `System(_)` (is_safe_auto allows non-sweep system entries, which are root),
    `Home` entries of kind `Trash`, `TempEntry`, `SnapUserData` even if ticked, `Container`,
    `Volume`, `Running`, `Prune`.
  - `Target::Remote(_)` (from the remote plan): allowed through `is_safe_auto`, which the remote
    plan makes true for dev cache rows not `busy` and for Docker items; the open-cwd check for
    them runs in the host script.
- Auto runs build their candidates with `ai_candidates_for(Allowance::Auto)` (a parameter added to
  `ai_candidates`), which sets `safe_auto = allowed(..)`; `Allowance::Drawer` keeps `is_safe_auto`.
  Eligibility in the pick is `safe_auto` alone (`eligible_for`, `ai_pick.rs:62-64`; `default_ticked`
  is only a hint sent to Claude), and `rule_pick` takes every eligible item, so with Claude off every
  allowed log is picked; Claude may leave logs out. Logs are therefore eligible only in auto runs.
- `plan(candidates, pick, limits) -> AutoPlan { items, bytes, over_cap }`: the pick, filtered again
  through `allowed`, capped at `auto_max_gib` and `MAX_AUTO_ITEMS = 300` in scan order. An SSH
  plan is capped at `min(MAX_AUTO_ITEMS, MAX_REMOTE_BATCH) = 256`, so it is always one remote batch.
- Before starting: `cleanup::prompts(&items) == 0` else `auto::Error::NeedsRoot`;
  `Selection::with_remember_polkit(false)`.
- `revalidate(pin, scan, ids, window)` (`window/cleanup_drawer/revalidate.rs`, factored out of
  `phone_items` and shared by the phone and auto runs): the pinned snapshot's pane cwds; scan id;
  `Workspace` items still a `merged_cleanup::candidates` entry and not inside an open cwd; `Cache`
  items (build artifacts) refused when `inside(open, cache.root)` or the cache path holds or is
  inside an open cwd; `Home` items through `open_for`.
  As built (P2.T5): a cache counts as open only when a pane is inside its root (a pane at ~ blocks
  nothing); a `Home` item when a pane is inside its path. For `Requester::Auto` it also keeps only
  what `auto::allowed` lets go (the rest skipped with `Reason::NotAuto`) and refuses the whole run
  with `auto::Error::NeedsRoot` if any `Target::System` is named, whatever ids it was given; the
  computer-side check is `Target::System`, not `cleanup::prompts`, which reads this machine's Polkit
  state. Pane checks run when the countdown is asked for and at its end, not during a long
  removal (as the phone today). A phone whose item was opened gets the generic `not_allowed`
  refusal text (`PhoneRefusal::Open`). `State::Starting` gains `requested_by` (`phone`, the default
  for an older app; `auto`; `desktop`), with `device` `this computer` for `auto` and `desktop`, so the control protocol keeps a
  device name there. A countdown whose items were all skipped at its end starts no removal,
  lets its claim go, and reports what stayed and why as a run that freed nothing.
- Move the per-target `open` rule from `rows.rs` to `cleanup::overview::open_for` so drawer, phone
  and auto agree.
- `Requester::Auto(Trigger)`, `Trigger { AfterScan, Schedule, PhoneRunNow { device_id } }`, logged
  like `Audit` (the device name looked up for display only).
  The countdown's cancel log names its requester (today "Clean up from a phone cancelled",
  `phone.rs:350`).

### 4. Toggle (a): `[cleanup] auto_after_scan`
- `ScanOrigin { User, Control, Phone, Rescan, Schedule }` on the holder. On `Scan::Done` with the
  toggle on, its consent stamp present (section 7), and origin `User`, fire once: AI pick off the UI
  thread, `auto::plan`, then either a banner "Nothing safe to delete automatically", or apply ticks
  and a `Removal::Pending` countdown `AUTO_AFTER_SCAN_SECS = 10` with Cancel and "Review instead",
  then `revalidate`, then `start_cleanup_from(.., Requester::Auto(AfterScan))`.
- Closing the drawer during the countdown cancels it (it is not hidden): a user who opened the
  drawer only to look gets nothing deleted.
  As built (P4.T9): `ScanOrigin { Control, Phone, Rescan, User }`; `Schedule` comes with P5. A
  drawer starts as `Rescan` (deletes nothing) until its scanner says otherwise. It fires only when
  the scan ends with the drawer shown, so a scan hidden before it finished (its origin drops to
  `Rescan`) never fires, even when shown again. Anything that puts the countdown's drawer away
  cancels it, another drawer or a host switch (`Leave::MakeRoom`) included, where a phone's
  countdown is only hidden. The scan's claim is held through the pick (off the UI thread: consent
  read, then the AI pick); the countdown then claims again in the same update with
  `trigger: AfterScan`. The flag is checked again when the pick returns and when the countdown ends.
  Cancel clears the AI ticks, "Review instead" keeps them; both, and closing, record `Cancelled`. A
  run that ends records `Done` with freed, removed and left (cancelled if stopped); one whose items
  were all skipped records `Done` with nothing removed. An empty plan (caps included) shows
  "Nothing safe to delete automatically" and records nothing.
  Review fixes (P4.T9): the countdown's end reads the consent record again off the UI thread and
  deletes only while it still arms after-scan; another version's, broken or unreadable record stops
  it with a notice. A config reload that turns the flag off, or that fails, stops the countdown at
  once (recorded `Cancelled`). A refused countdown start says why and clears the AI's ticks. Lines
  ticked by hand while the AI picked skip the run ("you are choosing by hand"). Known gap: a reload
  that failed before the scan leaves the old config, flag on, in effect, and there is no cheap
  "last reload failed" signal to check at fire time; consent is still read then.

### 5. Scheduled runs (c): neutral module `housekeeping/`
Shared with row 18, so nothing here is shaped for files only.
- `housekeeping.rs`: `JobKind::{Files, Processes}` (both live: the state reader builds
  `Processes` records and history shows them as "Junk processes"; row 18 adds its runner),
  `JobResult::{Files { freed, removed, left }, Processes { stopped, left }}`, `housekeeping::Error`
  (thiserror) with one `#[error(transparent)] Housekeeping(#[from] housekeeping::Error)` variant in
  the crate's root `Error`.
- `housekeeping/schedule.rs`: `install(cx)` in `app.rs` inside `LaunchMode::Normal` only (never in a
  headless or pre-login instance; noted in that plan). A loop checks every `CHECK_EVERY = 15 min`
  (user decision 2026-12-26; a 30 s tick only drains `PENDING` when it holds records), first run
  `STARTUP_GRACE = 10 min` after launch.
- `due(now, stamp, every, launched) -> Off | NotYet(at) | Grace(at) | Now` per job kind: off when
  `auto_every_hours == 0` or the schedule consent is missing; never run means after grace;
  `now >= last_attempt + every`; a stamp > 1 day in the future counts as now; missed intervals give
  one run after the grace, no catch-up.
- Guards at `Now` (skip, record `last_skip { at, reason }`, retry next check, stamp untouched):
  claim or `SCAN` held; any visible cleanup drawer; any pending countdown; the cross-process lock
  held; on battery (`power::battery::on_battery() == Some(true)`, read off the UI thread; `None`
  counts as mains); no window whose endpoint 0 is a connected, verified local peer
  (`local_daemon_peer`); consent missing (`not_confirmed`).
- **Cross-process locks** (`housekeeping/lock.rs`, std `File::lock`/`try_lock`, stable since Rust
  1.89; the pinned toolchain is 1.96.1, so no new crate), always taken on the background executor:
  - the **run lock** `<state_dir>/housekeeping.lock`, taken with `try_lock()` by a scheduled or
    run-now job and held until its record is written; a held lock skips with `other_process`.
    Manual drawer runs do not take it.
  - the **state lock** `<state_dir>/housekeeping.json.lock`, taken with blocking `lock()` around
    every read-modify-write of `housekeeping.json` (stamp `last_attempt`, `last_skip`, records,
    `grant`, arm/disarm). All writes in a process go through one writer, `housekeeping::state::update(
    |state| ..)`, which takes the state lock, re-reads the file, applies the change and writes it
    atomically, so no write is based on a stale copy. Under both locks the job re-checks `due`
    before stamping `last_attempt`.
- **Separate entry point** (`window/cleanup_drawer/scheduled.rs`):
  `HerdrWindow::start_auto_cleanup(start: AutoStart, cx)` with `AutoStart { id, trigger, pin }`.
  It builds `Input` from endpoint 0 through a new `local_peer_snapshot()` next to
  `endpoint_snapshot` (reading `self.live` when endpoint 0 is selected, `endpoints[0].live`
  otherwise, and requiring `local_daemon_peer`). It never closes other drawers, never takes focus,
  and never replaces a visible or busy holder (refuses `Busy`); a hidden idle holder is replaced,
  keeping its `summary`. The window is the first in `autopilot::windows(cx)` order whose endpoint
  0 passes, the same order the phone uses.
- Run: hidden holder (origin `Schedule`), scan, pick (`Allowance::Auto`), plan; countdown
  `auto_delay_secs` (default 60) with a dry-run notification "Auto clean up will delete N items
  (about X) in 60 s. Open OFA to review or cancel."; `revalidate`; remove (no root); worktrees per
  section 2; toast "Auto clean up freed X: N removed, M left alone", done notification when
  notifications are on; record; drop; no rescan.
- Cancel: the drawer (closing during the countdown counts as cancel), the chip's Stop, the dry-run
  notification's click then Cancel, and the phone's new `POST /api/cleanup/auto/cancel` (section 8),
  which works in any phase.
- **Disk I/O**: every state-file read and write, the lock, and the battery read run on the
  background executor; the UI thread only reads the in-memory copy kept in `housekeeping/run.rs`
  and refreshed after each write. `PENDING` records are written by the loop, off the UI thread.
- `power/battery.rs` (under the existing `power` module): Linux `/sys/class/power_supply/*`
  (Mains/USB online means `Some(false)`; Battery Discharging with no mains online means
  `Some(true)`; none means `None`); macOS `pmset -g ps`; else `None`. Pure parsers over text or a
  directory. Coordinate with dispatch row 6 (power modes), which works in the same module.

As built (P5.T10): `schedule::install` starts the loop from `app.rs` now (tick 30 s, a full check
every 15 min; between checks the tick only drains `PENDING` when it holds records and reads no file
otherwise). Off the UI thread it resolves the state path
before taking `PENDING` (a missing one keeps them queued), drains the records, and follows the
`[cleanup]` table it reads from the config file then, not the windows' copy, so a confirm saved
before the windows reload is never undone; an unreadable config disarms and runs nothing. The
Settings reload hook (`menu/settings.rs`) also reads the config inside its background task.
Writes go through `state::update_if_at`, which checks again under the lock and writes only on a
change. A failed write puts the records back (`run::requeue`), a file of another version drops
them with a warning. The startup grace counts from an `Instant` taken at install, so a wall clock
change does not move it. A due job is not acted on yet: the runner and `begin_at` (lock, re-check
under it, stamp `last_attempt`) are wired in P5.T11. An unarmed schedule reads as `Due::Off`, so no
`NotConfirmed` skip is written; a skip is written only when its reason differs from the stored
`last_skip` or an attempt came after it, so `at` is when that streak began. The battery is read
only when a job is due; supplies with `scope` `Device` (wireless mice, keyboards, headsets) are
ignored; macOS runs `/usr/bin/pmset` bounded to 5 s; a failure, Windows and unknown supplies read
as mains.

As built (P5.T11): `schedule::check_with` begins a due job (`begin_at`) and returns `Polled { checked,
ready }`; the loop then calls `window::start_scheduled_cleanup`, which tries windows in
`autopilot::windows` order (active first) and stops at the first whose endpoint 0 is the verified
local daemon. `begin_at` no longer stamps: `started_at` stamps `last_attempt` once a window took the
run, else records the refusal as `last_skip` and keeps the interval (race-free, since the run lock
is held throughout). The loop holds `Ready` (the run lock) until no claim is held and no scan or
removal thread is still at work (`run_ended`, so a removal outliving its closed window keeps it),
and the run's record is written. The entry
is `HerdrWindow::start_auto_cleanup(trigger, ..)` in `cleanup_drawer/scheduled.rs` (no `AutoStart`
struct; the pin comes from a private `local_pin()` there instead of `dispatch/hosts.rs`). It refuses
`NoLocalPeer`, `DrawerOpen` (a shown drawer) and `Busy` (a drawer that runs or counts down, or a
claim held), claims with `Trigger::Schedule` from the scan on, and places a hidden drawer with no
focus change and no other drawer closed; a hidden idle drawer is replaced, keeping its summary. From
the scan on it is `auto`'s run under the schedule scope (`auto::scope_on`): the pick, `auto::plan`,
a countdown of `auto_delay_secs` announced every time, the first run included, by the dry-run toast
and a desktop warning posted even with notifications off (the Settings schedule confirm says so),
consent read again at its end, revalidation, and the removal. Open checkouts are skipped by the
panes of every local window, not only the run's own: the scan's open set and an automatic run's
revalidation add the other windows' local panes. The scan's claim is passed on to the countdown's (`RunClaim::pass_on`), so each run
leaves one record: `done` after a removal or when nothing was safe, `cancelled` otherwise, including
a countdown refused after the hand-over (`run::queue_cancelled`; `Record` has no reason field, so the
reason goes to the log and the drawer's note). A hidden
scheduled scan finishing says nothing. Not done here: cancelling from the notification's click, and
a gpui fake-clock test of the loop itself (its pieces are tested; the glue is not).

### 6. State `<state_dir>/housekeeping.json`
```
{ "version": 1,
  "consent": { "files": { "after_scan": Consent, "schedule": Consent, "ssh": Consent } },
  "jobs":    { "files": { "last_attempt", "last_finished", "last_skip": { "at", "reason" } } },
  "history": [ Record ] }
Consent = { "armed": bool, "settings": "<at>"?, "phones": { "<device id>": "<at>" } }
          (ssh: settings only; phones keyed by `Device.id`, remote/devices.rs:27-33)
Record = { "id", "kind": "files" | "processes", "at", "host", "trigger",
           "outcome": "done" | "cancelled" | { "failed": kind }, "result": JobResult,
           "items": [<= 50, clipped], "more" }
```
20 records per kind, newest first; reads capped at 256 KiB. Another version or a bad file reads as
empty, which fails closed: no consent, so nothing runs automatically. After a version mismatch the
writer never writes (a newer OFA's file is left intact); Settings and `ofa cleanup auto` say "The
automatic clean up state was written by another OFA version". A bad file of this version is moved
to `housekeeping.json.bad` before a fresh one is written.
`AfterScan` and `PhoneRunNow` runs are recorded too; each run is also logged with `tracing::info!`.
As built (P3.T7): a file that is there but cannot be read now (permissions, I/O) reads as no
consent (`Found::Unreadable`) and the writer refuses with its I/O error, never moving it to `.bad`;
only torn, invalid, oversized or wrong-shape content is `Bad`. An oversized file of another version
is taken for `Bad` too (accepted). History is read leniently: a record or `last_skip` this OFA
cannot read (a newer kind, trigger or reason) is left out, not the whole file. A change to the
consent's shape, or to anything else read strictly, needs a `VERSION` bump. Phone stamps keep the
newest 32 per scope, so `fit` can always bring the file under 256 KiB. P5.T10's loop calls
`state::update` for `follow_config` only when the read state shows a change, so a quiet check
writes nothing.

### 7. Consent, settings, CLI
- **Consent: stamps and the armed bit.** Scopes: `after_scan` (toggle a), `schedule` (also covers
  phone run-now), `ssh` (widening to SSH hosts; Settings only, user decision 2026-12-26).
  - An automatic scope acts only when its config flag is on **and** its `armed` bit is set.
  - `armed` is set only by `housekeeping::state::grant` (the Settings confirm dialog, the phone's
    nonce confirm) and by a turn-on through Settings or the phone route. It is cleared by any
    turn-off: Settings, the phone, `ofa config set`/`unset`, or a hand edit, which the loop notices
    at each check and on each config reload (it disarms a scope whose flag it sees off). So a flag
    turned off and back on by hand or by `ofa config set` stays inactive until confirmed again.
  - Stamps (`settings`, `phones[device id]`) are kept forever and serve only the phone's
    first-time skip: the phone confirms the first time **that phone** (by `Device.id`, its name is
    only for display) turns a scope on; with its own stamp a later turn-on arms without a new
    confirm. A Settings stamp does not count for a phone.
  - Settings shows its confirm dialog on every turn-on, writes the `settings` stamp and arms.
  - Changing the interval, delay or cap needs no new confirm and keeps `armed`; adding a scope
    needs it.
  - A flag on but not armed (a hand edit, or on after a turn-off the loop saw): nothing runs;
    Settings, `ofa cleanup auto` and the phone say "On in the config file but not confirmed:
    confirm in Settings > Clean up"; the scheduler records skip `not_confirmed`.
  - `grant`, arm and disarm are written only through `state::update` (section 5); no control
    request reaches them.
- `Section::Cleanup` + `settings_window/pages/cleanup.rs`: after-scan toggle; schedule dropdown
  (custom hours field); countdown seconds; per-run cap (GiB); SSH toggle; last 5 runs with "Show
  all"; existing `docker_idle_hours`, `docker_keep`, `docker_max_uptime_days`. Turning on a scope
  opens a confirm dialog (what may be deleted, what never is); saved, and stamped, only on confirm.
  Only keys the user changed are written, so default values do not lock out older versions.
  As built (P3.T8):
  - The confirm is a panel on the page, not a modal window, like the other Settings confirms.
  - It asks when a change alters the scopes and `to_confirm(before, after)` is not empty.
    Another interval while armed saves at once.
  - Its confirm writes the key first (Editor::App), then `follow_config(after)` and
    `grant_settings(listed)` in one `state::update`, off the UI thread.
  - Turning a flag off disarms first, then removes its key, so a failed disarm changes nothing;
    either failure shows on the page. Another version's state file arms nothing here, so a
    turn-off under it only removes the key.
  - The "not confirmed" line has its own Confirm, which arms without writing the config.
  - Another version's or an unreadable state file blocks turning on, but not off.
  - The numbers and `docker_keep` are typed fields, saved on Enter or blur.
- `ofa config set`/`unset` compare the **effective** `[cleanup]` before and after the edit (covers
  `ofa config set cleanup '{...}'` whole-table values) and refuse when any of `auto_after_scan`,
  `auto_every_hours > 0`, `auto_ssh` (while auto is on) goes from off to on: "Turn automatic clean
  up on in Settings > Clean up". Turning off is allowed (and disarms). Hand edits of the config
  cannot enable it alone because of the armed bit; editing the state file by hand to arm it is
  circumvention, not a supported path; the docs say so.
- `ofa cleanup auto [status] [--json] [--window]` read-only (`--window` accepted per the shared
  contract; the state is app-global): settings, consent per scope, `next_due`, `last_skip`, run in
  progress, history of both kinds. No `run` command. `cleanup status` gains optional
  `hidden: true` and `requester: "auto"`.
  As built (P5.T12): `CleanupOp::Auto {}` (an empty struct, so a field sent with it is refused)
  answers `Reply::Auto { status: AutoStatus }`, built by `AutoStatus::new` from the effective
  `[cleanup]` of the `--window` (or caller's) window, `housekeeping.json` read on the background
  executor, `run::active()` and `schedule::since_launch()`. Scopes read `on`, `off` or
  `not_confirmed`; `next` comes from `schedule::files_due`, the same rule as the loop's; each
  history record carries at most 5 names of at most 300 bytes, the rest counted in `more`. The
  client prints it and exits 0. `cleanup status` now prints `hidden` (a line, and `"hidden": true`
  in `--json`); `requested_by: "auto"` was already sent.
  Review round: names from the state file or a window (items, host, window title) are printed
  through `printable()`; the history copied is capped at `MAX_RECORDS` per kind
  (`State::recent_history`), and host, phone id and window title at 300 bytes, so a hand-edited
  file cannot push a reply past the message bound; a schedule on whose interval cannot be counted
  says so. Docs ahead of code: the phone sentences in AGENTS.md, `docs/cli.md` and the user guide
  (turning it on from a phone, a phone's run now, cancel) describe P5.T13, and the SSH sentences
  describe P6; until P6 the Settings SSH toggle is saved and confirmed but does nothing. No release
  ships before P5.T13, P6 and P7.

### 8. Phone routes (`remote/cleanup.rs`, `remote/cleanup_auto.rs` new)
All POSTs: `confirm_gate` (403 `cleanup_disabled` unless `phone_cleanup = confirm_on_phone`, so Off
and Ask both refuse), then `terminal_gate` (the secret). Two new slots in `Cooldowns`: `auto`
(settings) and `run`, using the existing 30 s `COOLDOWN`; a refused call gives its slot back, like
`remove`.
- `GET /api/cleanup` gains optional `auto`: `{after_scan, every_hours, ssh}` (the flags) for any
  paired phone; `consent`, `next_due`, `last_skip`, `running: {run, phase, host, trigger,
  countdown_left}` and the last 5 records only under `confirm_on_phone` behind the secret.
- `POST /api/cleanup/auto` body `{after_scan?: bool, every_hours?: u64, ssh?: false, confirm?: string}`.
  Turning off (including `ssh: false`) and changing `every_hours` (bounds as in Config) apply at
  once, `200` with the new `auto`; `ssh: true` is refused `403 ssh_at_computer` ("Turn SSH devices
  on in Settings > Clean up on the computer"). Turning on a scope this device has a stamp for
  arms it at once. Turning on a scope without this device's stamp returns `409 {"confirm_needed": true, "nonce", "scopes", "text": {"deletes": [...],
  "never": [...]}, "expires_in": 120}`; the phone shows that text on its confirm screen and repeats
  the body with `confirm: nonce`, then the server writes `phones[device id]`, arms those scopes and
  writes the config. The nonce is single-use, bound to the `Device.id` and the scopes, kept in
  memory (one per device id), and expires after 2 min. The server cannot prove the phone showed the screen; the nonce
  only proves a second, deliberate request after the text was fetched. The phone app must show it.
- `POST /api/cleanup/auto/run` body `{}`: runs this machine only, never SSH devices. Needs the
  schedule on (`auto_every_hours > 0`) and armed (`409 {"reason": "schedule_off"}` otherwise; the
  phone turns it on first, with its confirm the first time). Records
  `Trigger::PhoneRunNow { device_id }`. Keeps the claim/`SCAN`, visible-drawer, pending-countdown,
  cross-process-lock, verified-local-peer and consent guards (`409 {"reason": "busy" |
  "drawer_open" | "countdown" | "other_process" | "not_local" | "not_confirmed"}`). Skips the
  interval, the grace and the battery guard, because a person asked. Runs the normal countdown with
  its dry-run notification; stamps `last_attempt`. `202 {"run", "starts_in"}`.
- `POST /api/cleanup/auto/cancel` body `{run}`: cancels that auto run in any phase (scan, pick,
  countdown, removal; auto never runs a root command) through `ACTIVE.cancel`, whatever window runs
  it. `409 nothing_running` when no run or another id. No cooldown.
- The existing `phone_cleanup_cancel` keeps cancelling only the phone's own pending countdown.
- As built (P5.T13): the routes sit in `remote/cleanup_auto.rs` (`Cooldowns::auto_route`, one
  arm in `api.rs`); the gate is `confirm_gate` then `secret_gate`, as for `/remove`. The nonce
  (16 random bytes, hex) lives in `Cooldowns::nonces`, one per device id (at most 16 kept), and
  any use spends it. The confirm text is the Settings confirm's own `tr()` strings. New `Backend`
  methods read the config (`Config::load`) and the state file and write them on the HTTP thread;
  the key write goes through the shared `config::AutoChange` (the Settings page's `Change`, moved
  down). Run now: `run::active()` first (busy), then `try_run_lock` (other_process), then the UI
  thread starts `start_automatic_cleanup(Trigger::PhoneRunNow { device_id })`; on a start the
  HTTP thread stamps `last_attempt` and a thread holds the lock until `run_ended()` and drains
  the records. `Refused::Busy` split off `Countdown`. Cancel: `run::cancel(id)` sets the claim's
  flag, then the window holding it cancels its countdown or stops its scan or removal; an AI pick
  still running sees the flag when it returns. The scan's claim is now carried into the countdown
  (`carry_auto_claim`), so a run keeps one id from scan to removal, and a scheduled scan's
  trigger is read from its claim, so a run now stays `PhoneRunNow`. `ActiveRun` gains `host` and
  `countdown_until`.
  Review round: run now answers `starts_in` from `automatic_countdown_secs` (the window's own
  `Requester::delay`, so today `PHONE_DELAY_SECS` for a run now) and `after_scan_and_pick: true`;
  `AppBackend::send` lets `pump/auto_run::settle` keep the lock in the holder when the UI thread
  does not answer in time, until it answers late (stamping a late start) or drops the job; the
  holder polls every 250 ms; a 200 that changed nothing gives the slot back; the `auto` field
  reuses the config and state read for 3 s (`ViewCache`), cleared when a change is written; the
  cleanup arms moved to `remote/api/cleanup_routes.rs`.

### 9. SSH hosts (P6, after the remote plan's v1)
- After the local part of a scheduled job (not a phone run-now), each enabled, connected SSH
  endpoint that the remote plan supports (Linux, SSH target) runs in turn, when `auto_ssh` is on and
  the `ssh` stamp (Settings only) is present, pinned by `endpoint_id` like section 2, through the same holder and claim, one record
  each; unconnected or unsupported hosts are recorded as skipped. Each has its own countdown; the
  dry-run notification of the next host replaces the previous one (same tag).
- Scope is the remote v1 only: the fixed dev-tool cache table, dangling Docker images and the build
  cache. No worktrees, no build artifacts, no logs, no root or `sudo` on hosts. The remote removal
  runs through `teleport::Host` from the pinned endpoint's `ConnectTarget`, so it works when the
  window shows another endpoint.
- Toggle (a) on an SSH drawer scan needs both the `after_scan` and the `ssh` stamps, and uses the
  same remote items.
- `[cleanup] auto_ssh` (default false, so nobody sees "on but not confirmed" by default); Settings
  turns it on with its own confirm, which writes the `ssh` stamp.
- As built (P6.T14): the job decides at `begin_at` whether it goes on to devices (`ssh` on and armed);
  the loop asks `start_next_scheduled_device` each time the run it holds ends, before letting the lock
  go, and `housekeeping::devices::Round` gives each SSH target one turn per job (two sessions on one
  device run once). A device run is gated by `scope_on(scopes, trigger, RunsOn::SshDevice)`: its scope
  and `ssh`, never `PhoneRunNow`, in the config on the UI thread and in the consent record at the pick
  and at the countdown's end. Skips are records with an optional `skipped` reason (`busy`,
  `disconnected`, `in_use`, `turned_off`, `unidentified`), outcome `done` and nothing removed, so an older reader
  shows a run that removed nothing. "Busy" device means its window's drawer shows or runs, or the run
  is claimed; `in_use` means nothing was eligible because a program uses every offered cache (or its
  `ps` cannot list programs); both are settled only once the consent record reads armed. A device
  whose scan fails (unsupported, unreachable) is recorded `unreachable`; a scan someone stopped is
  recorded cancelled. A job's run cancelled (on this machine or a device) ends the job: every device
  left is recorded `cancelled`, none contacted. A hidden drawer holding a report someone scanned is
  never replaced (`busy`). No window on this machine's own session means no local run and so no
  device run. Pane folders match by the SSH target spelling only, not aliases or IPs, unattended too.
  The removal runs under `RemoteTrigger::Automatic`, batches of `AUTO_REMOTE_BATCH`.

## AGENTS.md exception (add under "Command Line" after the 2026-12-22 entries)

- Exception (user decision 2026-12-25): automatic clean up deletes without a
  dialog once it is turned on and confirmed (off by default). It is confirmed
  in Settings > Clean up, or on a phone the first time that phone turns it on;
  OFA keeps the confirmation in its state file, and any turn-off clears it, so
  `ofa config set` and config edits do not turn it on alone (editing the state
  file by hand is circumvention, not a supported way). It runs after a scan the
  user started in the drawer, on the user's schedule, or when the phone asks
  for a run now. It covers this machine and, only when the user turned SSH
  devices on in Settings on the computer, connected SSH devices on the schedule
  and after a drawer scan of that device; the phone never turns SSH devices on
  and its run now covers this machine only. It deletes only what the AI pick selects among
  `cleanup::auto::allowed` items. On this machine: project build caches outside
  open checkouts, dev tool and app caches that start ticked, user log files the
  scan offers, dangling Docker images and the Docker build cache, and clean
  worktrees of merged pull requests not open in a pane. On SSH devices: only
  the fixed dev tool cache table, dangling Docker images and the Docker build
  cache. It never removes Docker volumes or containers, never runs anything as
  root, through Polkit or with `sudo`, and never touches Trash, temp files,
  snap data, system logs, or what a pane is in. This feature never stops
  containers; junk process clean up has its own exception. Each run waits a
  cancellable countdown, checks every item again, is kept in a bounded history
  (`ofa cleanup auto`), and says what it did in a toast and the history, and in
  a desktop notification when notifications are on. The phone may turn it on
  and off, change the interval, start a run now and cancel a run, behind
  `phone_cleanup = confirm_on_phone` and the secret.

## Config (`[cleanup]`, optional; old files parse unchanged)

| key | type | default | bounds |
|---|---|---|---|
| `auto_after_scan` | bool | false | |
| `auto_delay_secs` | u64 | 60 | 10..=600 |
| `auto_every_hours` | u64 | 0 (off) | 0 or 6..=2160; Daily 24, 3 days 72, Weekly 168 |
| `auto_max_gib` | u64 | 50 | 1..=4096 |
| `auto_ssh` | bool | false | read only when auto is on; Settings only |

Fields sorted; out-of-range refuses the file; `deny_unknown_fields` means an older OFA refuses a file
with these keys (changelog body). Only changed keys are written.

## i18n
`window.tsv`: "Deleting {} AI-picked items (about {}) in {} s", "Review instead", "Stop", "Cleaning
up {}/{}", "Cleaning up on {} {}/{}", "Nothing safe to delete automatically", "Auto clean up will
delete {} items (about {}) in {} s", "Auto clean up freed {}: {} removed, {} left alone", "Clean up
finished", "Scan finished: {} items, {}", "Auto clean up", "Clean up is running in window {}",
"Worktrees skipped: the window shows another device", history rows. `settings.tsv`: page, rows,
schedule choices, confirm dialog, "On in the config file but not confirmed".

## Behaviour examples
- Close the drawer during a scan: chip "Cleaning up"; later toast "Scan finished: 41 items, 18.2
  GB"; reopening shows the report.
- Toggle (a) on: AI picks 23 of 41 (no system, volumes, open checkouts), 10 s banner, deletion,
  notification "Clean up finished: freed 12.4 GB". Closing the drawer during the 10 s cancels it.
- Weekly, laptop on battery at the due time: skipped (`on_battery`), runs at the next check once
  plugged in. Run now from the phone on battery: runs.
- App closed 9 days with Daily: one run 10 min after launch, then daily from that attempt.
- Drawer open mid-selection at the due time: deferred until it closes.
- Phone turns the schedule on for the first time: confirm screen on the phone, then on, even when
  Settings had confirmed it before; the same phone turning it off and on again later: no second
  confirm. Another phone: confirms once too.
- Phone sends `ssh: true`: refused, "Turn SSH devices on in Settings > Clean up on the computer".
- Schedule turned off with `ofa config set cleanup.auto_every_hours 0`, then back to 24 by hand:
  nothing runs; Settings says "not confirmed".
- `auto_every_hours = 24` set by hand with no stamp: nothing runs; Settings says "not confirmed".
- Two OFA processes: only the one holding `housekeeping.lock` runs; the other records
  `other_process`.

## Tests (deterministic, topic files)
- `housekeeping/tests/due.rs`: off, no consent, first run after grace, boundary -1 s/+0 s, missed
  intervals give one run, future stamp resets.
- `housekeeping/tests/state.rs`: round trip, bad/oversized/other version read as empty and fail
  closed, 20 cap per kind, clipping, a `processes` record kept and shown.
- `housekeeping/tests/consent.rs`: flag on but not armed does nothing; grant arms; every turn-off
  disarms, including the loop seeing the flag off after a hand edit or `ofa config set`; off then on
  by hand stays inactive; the phone skip needs that `Device.id`'s own stamp (a renamed phone keeps
  it, another device with the same name does not); stamps kept on off; adding a scope needs a
  confirm; interval change keeps `armed`; `ssh` accepts only Settings.
- `housekeeping/tests/writer.rs`: two writers (threads standing in for processes) under the state
  lock never lose an update; a version mismatch is never overwritten; a bad file is moved to
  `.bad`.
- `housekeeping/tests/lock.rs`: second holder skips with `other_process`; due re-checked under the
  lock.
- `housekeeping/tests/run.rs`: dropping the claim of an unsettled auto run pushes `Cancelled`
  without I/O; a settled auto run or a manual run pushes nothing; the loop writes pending records.
- `cleanup/auto/tests/filter.rs`: `allowed` for every `Target` variant incl. every `System` part,
  open caches/workspaces, Home Trash/Temp/Snap with `ticked` forced, `UserLog` allowed only by
  `auto_only`; `is_safe_auto` unchanged (drawer still never picks a log); `plan` drops ids outside
  the set, caps, `NeedsRoot`, `remember_polkit` false.
- `power/tests/battery.rs`: sysfs fixtures, `pmset` text, none means `None`.
- `window/cleanup_drawer/tests/background.rs` (gpui): close during scan leaves cancel unset; Escape,
  Claude drawer, orchestrator popup, host switch hide; right-bar toggle, `control_open_cleanup` and
  the phone's `open` re-show a hidden holder; Stop cancels, refused during root; hiding during a
  root command; hidden settle toasts without rescan; reopen shows summary; window close records
  `Cancelled`. Update `tests/escape.rs`, `tests/other_drawers.rs`,
  `endpoint/lifecycle_tests/cleanup_escape.rs`, `tests/failure.rs`.
- `window/cleanup_drawer/tests/claim.rs`: claim handed to the post-removal rescan; claim moves when
  the drawer is replaced; manual `Busy` names the other window; auto refused while a manual claim is
  held; release on settle and drop; scheduler defers while a drawer is visible.
- `window/cleanup_drawer/tests/pin.rs`: host switch during a countdown and during removal with the
  run pinned; boot change refuses; worktrees skipped when another endpoint is shown.
- `window/cleanup_drawer/tests/auto_after_scan.rs`: once for `User`, not Control/Phone/Rescan;
  Cancel; Review instead; close during countdown cancels; a pane opened in a picked checkout or
  build-artifact root during the countdown skips it.
- `window/cleanup_drawer/tests/scheduled.rs`: entry point refuses without a verified local peer,
  does not close other drawers or take focus, refuses a visible holder, replaces a hidden idle one;
  battery `None` runs.
- `config/tests/cleanup.rs`; `control/tests`: CLI refusals including the whole-table value,
  `cleanup auto` output with `--window`; protocol round trip.
- `remote/tests/cleanup_auto.rs`: Off / Ask / `confirm_on_phone`; the secret; cooldown and give
  back; first-enable 409 then nonce confirm writes `phones[device id]` and arms; a Settings stamp
  alone still gets 409; a second turn-on by the same device id arms at once, by another device gets
  409; wrong, reused, expired or other device id's nonce refused; `ssh: true` refused, `ssh: false`
  applies and disarms; run-now never includes SSH devices; run-now with the schedule off or not
  armed (`schedule_off`), while a drawer is visible (`drawer_open`), on battery (runs); its record
  carries the device id; cancel by run id in scan, countdown and removal; optional `auto` field
  visibility.

## Manual QA (not done)
- [ ] Close drawer during scan/removal: chip, toast, notification, click reopens; worktrees go
  through Herdr.
- [ ] Toggle (a): banner, Cancel, Review instead, close cancels; nothing from System, volumes,
  containers, open checkouts ever ticked.
- [ ] Custom 6 h, stamp moved back 7 h, relaunch: run after grace, countdown and done
  notifications; `ofa cleanup auto` shows it.
- [ ] Laptop unplugged: skipped; plugged: runs.
- [ ] `ofa config set cleanup.auto_every_hours 24` and `ofa config set cleanup '{auto_every_hours=24}'`
  refused; `0` works.
- [ ] Settings confirm dialog; phone: first enable confirms on the phone, interval change, run now,
  cancel; light/dark screenshots.

## Risks
- Unattended deletion of something wanted: rebuildable items and user logs only, countdown,
  re-checks against the pinned endpoint, history, per-run cap (long rebuilds such as
  node_modules/target still possible).
- Odd Claude ids filtered twice; network on the job thread.
- Window closed mid-run cancels; recorded `Cancelled` by the loop; lost at quit.
- Notifications off: toast and history still tell.
- Downgrade broken by `deny_unknown_fields`.
- Wrong battery reading counts as mains.
- Phone consent: the server cannot prove the confirm screen was shown.
- SSH deletion only within the remote plan's v1 checks.

## Open questions (defaults)
1. Tagged-but-unused Docker images? Default no (dangling + build cache).
2. Claude for scheduled runs? Default: company assistant setting.
3. Toggle (a) countdown 10 s fixed. Default yes.
4. SSH: all connected hosts (default) or a picked list.
5. Warn on window close/quit during a hidden removal? Default no.

Decided and applied: logs (decision 1, through `auto_only`); phone control (decision 7, section 8).

## Phases and tasks

| Task | Files | Work | Done when | Done command | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P0.T0 | `window/cleanup_drawer.rs`, new `window/cleanup_drawer/group_view.rs` | move group rendering out, no behaviour change | `just ci`; file well under 1,000 | `just check-file-size` and `cargo test -p ofa --locked -- window::cleanup_drawer::tests` | normal | sonnet medium | opus medium |
| P1.T1 | `window/cleanup_drawer.rs`, new `cleanup_drawer/background.rs`, `background_run.rs`, `cached.rs`, `control.rs`, `render.rs`, `right_bar.rs`, `endpoint.rs`, `claude_drawer.rs`, `orchestrator/tab.rs`, `removal.rs` hooks, new `housekeeping.rs` + `housekeeping/run.rs`, tests | `visible`, `hide_or_close` before `let_go`, re-show on every replace path, Stop, `Slot::claim`/`CLEANUP_RUN` with hand-off, app-global `ACTIVE`/`PENDING`, no hidden rescan, `hidden` in State | background + claim tests; old close tests updated | `cargo test -p ofa --locked -- window::cleanup_drawer::tests::background window::cleanup_drawer::tests::claim housekeeping::tests::run` | critical | opus high | opus high + advisor |
| P1.T2 | `background.rs`, `window/system_notifications.rs`, `i18n/vi/window.tsv` | chip, settle toast, `post_cleanup_done` + click | gpui toast test; delivery Off posts nothing | `cargo test -p ofa --locked -- window::cleanup_drawer::tests::background window::system_notifications` | normal | sonnet high | opus medium |
| P1.T3 | new `cleanup/pin.rs`, new `cleanup_drawer/pin.rs`, `removal.rs` hooks, `merged_cleanup.rs`, `dispatch/hosts.rs` | `RunPin`, guards through `endpoint_snapshot(position(id))`, worktree skip | pin tests | `cargo test -p ofa --locked -- window::cleanup_drawer::tests::pin` | critical | opus high | opus high + advisor |
| P2.T4 | new `cleanup/auto.rs`, `cleanup/auto/tests/filter.rs`, `cleanup/overview.rs` (`open_for`), `rows.rs`, `pick.rs` (`Allowance`) | `allowed`, `auto_only`, `plan`, caps, NeedsRoot, `auto::Error` | every Target variant covered; drawer pick unchanged | `cargo test -p ofa --locked -- cleanup::auto::tests cleanup::tests::ai_pick` | critical | opus high | opus high + advisor |
| P2.T5 | `cleanup_drawer/phone.rs`, new `cleanup_drawer/revalidate.rs`, `removal.rs` hooks | shared pinned `revalidate` incl. caches, `Requester::Auto`, requester-aware cancel log | phone tests green; open-during-countdown tests | `cargo test -p ofa --locked -- window::cleanup_drawer::tests::phone window::cleanup_drawer::tests::auto_after_scan` | critical | opus medium | opus high |
| P3.T6 (Base: 7118f0c9) | `config/cleanup.rs`, `config/edit.rs`, `control/client/settings/config.rs`, tests | five fields, bounds, effective-table refusal | config + CLI tests incl. whole-table value | `cargo test -p ofa --locked -- config::tests::cleanup control::tests` | high | sonnet high | opus medium |
| P3.T7 (Base: 7118f0c9, with P3.T6 uncommitted) | new `housekeeping/state.rs`, `housekeeping/tests/{state,consent}.rs` | state file, consent stamps, `grant`, fail closed | state/consent tests | `cargo test -p ofa --locked -- housekeeping::tests::state housekeeping::tests::consent housekeeping::tests::writer` | critical | opus medium | opus high |
| P3.T8 (Base: 0ab8a19b) | `settings_window/section.rs`, `catalog.rs`, new `pages/cleanup.rs`, `i18n/vi/settings.tsv` | page, rows, confirm and stamp on enabling, "not confirmed" line | page test; screenshots | `cargo test -p ofa --locked -- settings_window` | high | sonnet high | opus medium |
| P4.T9 (Base: b2e95ca7) | new `cleanup_drawer/auto.rs`, `ai.rs`, `phone/view.rs` | `ScanOrigin`, fire-once (a), countdown, close cancels | auto_after_scan tests | `cargo test -p ofa --locked -- window::cleanup_drawer::tests::auto_after_scan` | critical | opus high | opus high + advisor |
| P5.T10 (Base: 9ac75762) | new `housekeeping/schedule.rs`, `housekeeping/lock.rs`, `power/battery.rs`, `power/tests/battery.rs`, `housekeeping/tests/{due,lock,run}.rs` | `due`, loop, lock, pending writer, battery | due/lock/run/battery tests | `cargo test -p ofa --locked -- housekeeping::tests power::tests::battery` and `just lint-linux` and `just lint-windows` | high | opus medium | opus high |
| P5.T11 (Base: 9b0e7f87) | `app.rs`, new `cleanup_drawer/scheduled.rs`, `dispatch/hosts.rs` (`local_peer_snapshot`) | separate entry point, guards, dry-run notification, records | scheduled tests; gpui fake-clock run records history | `cargo test -p ofa --locked -- window::cleanup_drawer::tests::scheduled` | critical | opus high | opus high + advisor |
| P5.T12 (Base: 714e1dd5) | `control/*/cleanup*`, `docs/cli.md`, `docs/user-guide.md`, `README.md`, `skills/ofa-browser/SKILL.md`, `AGENTS.md` | `cleanup auto` status with `--window`, docs, exception text above | protocol/client tests; `git diff --check` | `cargo test -p ofa --locked -- control::tests` and `git diff --check` | high | sonnet medium | opus medium |
| P5.T13 | `remote/cleanup.rs`, new `remote/cleanup_auto.rs`, `remote/api.rs` routing, `remote/tests/cleanup_auto.rs`, `docs/remote.md` | GET field, settings/run/cancel routes, nonce confirm, cooldowns | phone route tests | `cargo test -p ofa --locked -- remote::tests::cleanup_auto` | critical | opus high | opus high + advisor |
| P6.T14 (Base: 937d5774) | after remote plan R1.T1-R3.T5: `housekeeping/schedule.rs`, `cleanup_drawer/scheduled.rs` | SSH auto per connected Linux host, pinned, remote v1 items only | fake-runner tests; no root, no worktrees on hosts | `cargo test -p ofa --locked -- window::cleanup_drawer::tests::scheduled cleanup::remote::tests` | critical | opus high | opus high + advisor |
| P7.T15 | `android/.../CleanupModels.kt`, cleanup screen | auto status, toggles, interval, run now, cancel, first-enable confirm screen showing the server text | builds; screenshot | `cd android && ./gradlew assembleDebug` and a screenshot | high | sonnet high | opus medium |

Order: P0, then P1.T1 ∥ P2.T4; P1.T3 and P2.T5 after P1.T1; then P3, P4, P5 (P5.T13 after P3.T7);
P6 after the remote plan; P7 after P5.T13. `just ci` per task; `just lint-linux` and
`just lint-windows` for the `power/battery.rs` and lock gates.

Phases check: every task row above has an id (P0.T0-P7.T15), its files, a done criterion, a done
command (the focused `cargo test` filter it adds, run before `just format` and `just ci`), and a
worker and reviewer model with effort.
