Status: plan written 2026-12-27, advisor review applied, waiting for the user's answers to the open questions
Path: full. It stops processes and containers without a dialog, adds an AGENTS.md exception, stored consent, config keys, control protocol fields and phone routes.
Depends on: docs/plans/2026-12-25-auto-cleanup.md as built (P1-P5: `housekeeping/` run state, state
file, consent, schedule loop, run lock, phone routes). It does not wait for that plan's P6 (SSH).

# Clean up: junk processes, stopped in the background and on a schedule

User decision (2026-12-25, dispatch row 17/18, `docs/plans/2026-12-25-dispatch.md:32`):
- Junk means three things:
  - orphans left by closed panes: dev servers, node/vite, test runners, MCP servers, child claude;
  - hung tools the app started: language servers, debug adapters;
  - running Docker containers that no open project uses.
- Background and scheduled runs stop them automatically (SIGTERM, wait, then SIGKILL) and report
  afterwards.
- It never touches system or root processes, or the processes of a pane that is still open.
- Reuse `processes.rs`, `menu/app_processes` and `cleanup/docker/running.rs`. Record an AGENTS.md
  exception. Share the scheduler with row 17.
- The loop checks every 15 min (user decision 2026-12-26, already `CHECK_EVERY`).

Constraint from the task brief: it never touches processes another user owns.

## Goals
- (a) **Find junk** on this machine with rules that fail closed. Whatever OFA cannot prove to be
  junk is left alone.
- (b) **Stop junk** in a fixed order:
  1. Re-check identity (pid and start time) and the junk rule.
  2. Send SIGTERM.
  3. Wait a bounded time.
  4. Re-check, then send SIGKILL.

  Signals go to exact pids only. A junk container is stopped with `docker container stop`, by id
  and after a re-check. It is never removed.
- (c) **Scheduled and background runs**: Off / every 15 min / hourly / every 6 h / daily / custom
  minutes. They share the schedule loop, the run claim, the run lock and the history with
  automatic file clean up. Settings also has a "Run now" that runs in the background.
- (d) **Consent** is stored in `housekeeping.json` the same way automatic file clean up stores it:
  a flag in the config file plus an armed bit and stamps. `ofa config set` and hand edits never
  turn it on alone.
- (e) **Report after each run**: a toast, a desktop notification when notifications are on, a
  history record, `ofa cleanup junk`, and the phone.
- (f) **Phone control** behind `phone_cleanup = "confirm_on_phone"` and the secret: turn it on or
  off, change the interval, run now, cancel, and see status and history.

### Examples
- A pane ran `npm run dev`, its `vite` child went into the background, and the pane was closed.
  `node …/vite` now runs reparented to pid 1, carries `HERDR_PANE_ID=w2S:p4` of a pane the
  connected daemon no longer has, has no controlling tty and is 40 min old. Junk (closed pane, dev
  server): SIGTERM, and it exits within 1 s.
- `npx -y @upstash/context7-mcp`, started by a `claude` in a pane closed yesterday, keeps running
  after its parent died. Junk (closed pane, MCP server). It ignores SIGTERM, so it gets SIGKILL
  after 10 s.
- `rust-analyzer-proc-macro-srv` is left after OFA's rust-analyzer connection was dropped and the
  server was killed. It carries this OFA's owner marker, and no live connection of this OFA owns
  it. Junk (left by an OFA tool).
- `typescript-language-server` is left by an OFA that crashed yesterday. Its marker names an OFA
  pid and start time that no longer exist. Junk (left by an earlier OFA).
- A `postgres` container of compose project `shop` is in `~/code/shop`, no pane of any window is in
  that folder, it has no `restart: always` policy and is not in `docker_keep`. Junk once Docker
  stopping is confirmed in Settings: `docker container stop`, newest member first.
- Not junk:
  - a `vite` in a pane that is open;
  - a `python` reparented to pid 1 whose `HERDR_PANE_ID` names an open pane (this happens on the
    dev machine today);
  - status-bar helpers and `node main.js …` monitors reparented to pid 1 with no tty. On the dev
    machine their pane is still open, and even after it closes they are no recognised kind;
  - a `tmux` server;
  - a `vite` launched under `nohup`;
  - a process of a Herdr session that no OFA window is connected to;
  - anything owned by root or another user;
  - anything younger than 10 min.

## Non-goals
- SSH devices, WSL, macOS and Windows. Junk clean up is Linux only (`/proc`, pidfd, and Docker
  stops are Linux only today). Settings and `ofa cleanup junk` say "Not supported on this
  platform".
- A countdown before stopping. The user decided on "report after". Each run is cancellable while
  it samples and between stops.
- Ending the processes of an open pane, the pane's own shell, the Herdr daemon or any OFA. Closing
  panes is Herdr's job, and the pane menu's process list already lets a person end one by hand.
- Detecting a "busy but hung" language server (rust-analyzer indexing at 100% CPU). Nothing in
  `lsp/` or `dap/` measures responsiveness today (no timeout or pending-since state), and high CPU
  is not hang. Hung here means ownership: no live connection owns the tool. See open question 3.
- Removing containers, volumes or images, or running anything as root, through Polkit or with
  `sudo`.
- A manual review list inside `menu/app_processes`. A later change may mark junk rows there. The
  Settings page and `ofa cleanup junk --list` show what a run would stop.

## Findings (code today)
- `processes.rs` (443 lines) lists one root's subtree with `sysinfo`:
  - `Root::{Pane, App}`;
  - `Watch::app()` at `:207`;
  - `identity()` at `:379`, which is the pid plus `start_time`;
  - `display()` at `:388`, which bounds untrusted names;
  - `kill()` at `:397`, which re-lists and checks `tree::check` against a live root;
  - `signal()` at `:429`, which sends SIGTERM only (Windows terminates instead).

  `tree::check` (`processes/tree.rs:126`) refuses once the root is gone (`RootExited`). That is
  correct for a pane's list but useless for orphans, whose pane is gone by definition. So the stop
  path here is new code, and it reuses only `Identity`, `display` and the refresh pattern.
- `sysinfo` 0.40.4 (lockfile) has `Process::environ()`, `user_id()`, `effective_user_id()`,
  `session_id()`, `start_time()` and `kill_with()`. `ProcessRefreshKind` can add `environ` and
  `user`. It has no controlling-tty or ignored-signal field: `/proc/<pid>/stat` field 7 (`tty_nr`)
  and `/proc/<pid>/status` `SigIgn` must be parsed. Another user's `environ` reads as empty.
- `rustix` 1.1.6 is a workspace dependency with the `process` feature (`Cargo.toml:86`). Member
  features add to the workspace's under `workspace = true`, so `ofa` already has it, and no
  Cargo.toml edit is needed. Its safe `pidfd_open` and `pidfd_send_signal` are at
  `rustix-1.1.6/src/process/pidfd.rs:29` and `:41`.
- Pane processes carry `HERDR_PANE_ID` (for example `w2S:p1`), `HERDR_TAB_ID`,
  `HERDR_WORKSPACE_ID` and `HERDR_SOCKET_PATH` (the daemon's JSON API socket, `…/herdr.sock`).
  - `ClientShellPane.pane_id` (`herdr-protocol/src/wire.rs:409`) uses the same ids. `tasks.rs:104`
    already matches `HERDR_PANE_ID` against them.
  - Snapshots carry no pids.
  - `listening_ports.rs` already reads `HERDR_SOCKET_PATH` from `/proc/<pid>/environ` and maps it
    to a daemon (`client_socket` `:96`, `session_name` `:103`). But `Daemon::owns` (`:82`) gives
    the benefit of the doubt to an empty or unknown socket, which is the wrong default here.
- On the dev machine (2026-12-27) the Herdr server runs with ppid 1, and its only children are pane
  shells.
  - Helpers started from a pane that is **still open** run reparented to pid 1, with no tty, the
    pane's env and no SIGHUP in `SigIgn`. They are status-bar helpers and two `node main.js …`
    monitors, so no kind in the table.
  - A `python` reparented the same way carries the id of another open pane.

  So "reparented and no tty" says nothing on its own, and `nohup` is not how users detach helpers.
  Nothing guarantees there is no subreaper either, so the rules must not depend on the parent pid.
- Language servers and debug adapters are spawned in exactly two places:
  - `lsp/connection.rs:96`/`:110`;
  - `dap/connection.rs:92`/`:100`.

  Dropping a `Connection` asks the server to exit and kills it after `EXIT_GRACE = 2 s`
  (`lsp/connection.rs:19`, `:218-236`). Grandchildren such as proc-macro servers and tsserver are
  not killed, and they reparent away from OFA. After a crash nothing marks them as OFA's.
  Anything set in a debug adapter's env also reaches the user's debuggee and whatever it spawns,
  so env alone cannot mark a tool.
- Docker:
  - `cleanup/docker/running.rs` groups running containers into units (`units` `:447`);
  - `excluded` (`:465`) covers `auto_remove`, testcontainers, `ofa.keep`, swarm and `docker_keep`;
  - `wanted_up` (`:477`) covers `open_stdin` and the `always`/`unless-stopped` restart policies;
  - `assess` (`:487`) gives `Why::{Orphaned, TaskEnded, Idle, LongRunning}`;
  - `RunningUnit.folder` is the resolved compose `working_dir`;
  - `overview::running_open` (`cleanup/overview.rs:61`) is false when `folder` is `None`, which
    must read as unknown here, not as unused.

  The stop (`cleanup/remove/stop.rs:39`, `pub(in crate::cleanup)`) re-lists the unit, refuses
  unless it has the same containers with the same start times, then requires `still_offered`
  (`:76`, the drawer's reasons) and stops each container newest first.
- Housekeeping is files-shaped in these places:
  - `Scope::ALL: [Self; 3]` (`housekeeping/state.rs:70`, a fixed length, which AGENTS.md
    discourages);
  - `Consents { files }` (`:149`);
  - `Jobs { files }` (`:193`);
  - `SkipReason` (`:156`);
  - `AutoScopes { after_scan, schedule, ssh }` (`config/cleanup.rs:127`);
  - `AutoChange` (`:86`);
  - `schedule::Check { every_hours, .. }` and `files_due` (`housekeeping/schedule.rs:128`, `:154`);
  - `run::Phase` (`housekeeping/run.rs:40`) has no sampling or stopping phase;
  - `run::Start.window: WindowId` (`:50`).

  `JobKind::Processes` and `JobResult::Processes { left, stopped }` already exist
  (`housekeeping.rs`). `State` is read without `deny_unknown_fields`; `[cleanup]` has
  `deny_unknown_fields` (`config/cleanup.rs:23`).
- File sizes:
  - `housekeeping/schedule.rs` 636, `housekeeping/state.rs` 528;
  - `remote/cleanup_auto.rs` 743, `remote/api/cleanup_routes.rs` 57;
  - `settings_window/pages/cleanup.rs` 454 + `cleanup/view.rs` 375;
  - `control/protocol/cleanup/auto.rs` 160, `control/client/cleanup/auto.rs` 181;
  - Android `CleanupAutoCard.kt` 338, `CleanupAuto.kt` 262, `CleanupAutoCalls.kt` 103.

  New code goes in new files.
- Phone:
  - The routes go through `remote/api/cleanup_routes.rs:34` (`cleanup_auto::ROUTES`).
  - `cleanup_auto::cancel` (`:720`) calls `backend.cleanup_auto_cancel(run)` by `RunId`, whatever
    the kind. It must also work when no window holds the run.
  - `remote/processes.rs` sets the precedent: names, pids, CPU and memory only, never command
    lines or env.
- AGENTS.md (2026-11-29 exception): "Root groups, Docker volumes and containers still confirm on
  the computer". The 2026-12-25 file exception says: "This feature never stops containers; junk
  process clean up has its own exception".

## Design

### 1. Modules (each small, new unless named)
| File | Job | Target lines |
|---|---|---|
| `junk.rs` | module docs, `junk::Error` (thiserror), re-exports, `#[cfg(test)] mod tests;` | <80 |
| `junk/kinds.rs` | the recognised-kinds table and the never-list, one `macro_rules!` table, pure | <250 |
| `junk/facts.rs` | `ProcFacts` per process from one listing; pure parsers for `stat` `tty_nr`, `status` `SigIgn`/`Uid`, `environ` keys | <250 |
| `junk/panes.rs` | `PaneSets`: open pane ids per daemon API socket, from snapshots; strict socket match | <150 |
| `junk/classify.rs` | the rules of section 2, pure over `ProcFacts` + `PaneSets` + `Owners` | <300 |
| `junk/stop.rs` | section 3's stop sequence, with injectable `FnMut` for listing, signalling and waiting | <250 |
| `junk/docker.rs` | junk containers (section 2.3) and their checked stop | <200 |
| `junk/run.rs` | one run: sample, wait, sample, intersect, cap, stop, result; off the UI thread | <250 |
| `processes/marker.rs` | `OFA_TOOL_OWNER=<pid>:<start>` env marker: `mark(&mut Command)`, `parse` | <80 |
| `housekeeping/schedule/junk.rs` | `junk_due`, guards and begin for `JobKind::Processes` | <250 |
| `window/junk.rs` | gather `PaneSets` from every window on the UI thread, start a run, toast and notification | <250 |
| `settings_window/pages/cleanup/junk.rs` | the Settings section | <400 |
| `control/{protocol,server,client}/cleanup/junk.rs` | `ofa cleanup junk` | <200 each |
| `remote/cleanup_junk.rs` | phone routes | <450 |
| `android/.../remote/CleanupJunk{,Card,Calls}.kt` | phone card | <350 each |

The crate root `Error` gets one `#[error(transparent)] Junk(#[from] junk::Error)` variant, kept
sorted.

### 2. What is junk
One listing: `System::refresh_processes_specifics(All, true, nothing().with_cpu().with_memory()
.with_cmd(OnlyIfNotSet).with_environ(OnlyIfNotSet).with_user(OnlyIfNotSet))`, threads filtered
out as `processes.rs` does. Each process then gets its `/proc/<pid>/stat` and `status`, with bounded
reads. `ProcFacts { identity, parent, uid, euid, tty, sighup_ignored, name, argv0, args (≤ 32
args, each ≤ 512 chars, never stored or shown), pane: Option<PaneEnv { id, socket }>, owner:
Option<Identity> }`. Only the three env keys are kept, and the rest of the environ is dropped at
once.

#### 2.0 Never junk (checked first, and again before every signal)
Rules about the process alone:
- Its `uid` or `euid` differs from OFA's own, or is unknown. OFA's own uid comes from the same
  listing (its own process). If OFA runs as uid 0, the whole feature refuses (`runs_as_root`).
- It is pid 1.
- It started less than `MIN_AGE = 10 min` ago. This covers a new pane's shell that the snapshot
  does not list yet, and a tool just spawned.
- It ignores SIGHUP (`SigIgn` bit 0), that is it was started under `nohup` on purpose. Default
  "keep"; see open question 2.

Rules that also protect every descendant, by parent links in the same listing. A process is kept
when it **or any ancestor** up to pid 1:
- is this OFA or any live OFA (executable basename `ofa`). This covers an OFA started from a pane
  that later closed (`just run`): its AI-pick `claude`, MCP servers and `cargo test` children
  carry the closed pane's id, have no tty and match a kind;
- is a Herdr daemon (executable basename `herdr*`). This covers every pane shell and its tree
  while it is not reparented, whatever its pane id;
- has a controlling tty (`tty_nr != 0`). A live pane's foreground and background jobs share its
  pty, and a closed pane's pty is gone, so a tty means a live terminal holds it;
- carries a `HERDR_PANE_ID` that is open in the `PaneSets`, which covers a pane's process that
  was reparented;
- is a session holder from the `kinds.rs` never-list: `tmux`, `screen`, `zellij`, `sshd`, or an
  editor with terminals (`code`, `nvim`, `vim`, `emacs`, `zed`). Its descendants are a live
  session's work.

A second part of the never-list applies to the process itself only, whatever its env. It never
covers ancestors: `systemd --user` is the usual subreaper of every orphan, so as an ancestor it
would protect them all. These are:
- shells;
- `ssh`, `ssh-agent`, `gpg-agent`;
- `systemd*`, `dbus-*`;
- browsers;
- `docker`, `dockerd`, `containerd*`, `podman`;
- `sudo`, `su`, `pkexec`.

#### 2.1 Orphans of closed panes (`Why::ClosedPane { kind }`)
All of these must hold:
- It has `PaneEnv` with both keys non-empty. A missing or empty socket is unknown, never junk.
- `socket` maps to a daemon in the `PaneSets`. That set is built in `junk/panes.rs` from every
  window's endpoints whose target is this machine (`ConnectTarget::Local` or `Session`), that are
  connected and verified (`local_daemon_peer`), with a snapshot of the current boot. The mapping
  uses `client_socket(api) == target.socket_path()`, made `pub(crate)` from `listening_ports.rs`,
  and is strict: no benefit of the doubt. A socket of a daemon no window is connected to (a
  detached GUI, another session) means keep.
- Its pane id is not among that daemon's open panes, in both samples (section 4), with the same
  boot id in both.
- `kinds::kind(argv0, args, name)` is one of:

  | Kind | Matches (basename of argv0, or the script that `node`/`bun`/`deno`/`python*` run) |
  |---|---|
  | `DevServer` | `vite`, `next`, `nuxt`, `astro`, `webpack`/`webpack-dev-server`, `parcel`, `react-scripts start`, `nodemon`, `ts-node-dev`, `tsx watch`, `esbuild --serve/--watch`, `npm`/`pnpm`/`yarn`/`bun` `run dev/start/serve/watch`, `python -m http.server`, `uvicorn`, `gunicorn`, `flask run`, `manage.py runserver`, `rails server`, `puma`, `php artisan serve`, `php -S`, `cargo watch`, `trunk serve`, `hugo server`, `jekyll serve`, `air` |
  | `TestRunner` | `jest`, `vitest`, `mocha`, `playwright`, `cypress`, `pytest`, `cargo test`, `cargo nextest`, `go test`, an executable under `target/*/deps/` |
  | `McpServer` | an argv0 basename or script path segment matching `mcp-server*`, `*-mcp`, `mcp-*`, `@modelcontextprotocol/*`, or `npx`/`uvx`/`bunx` running such a package |
  | `ChildClaude` | `claude`, or `node …/@anthropic-ai/claude-code/cli.js` |

  The table lives once in a `macro_rules!` table that generates the match and `ALL`, sorted between
  keep-sorted markers. A bare `node` or `python` is not a kind.

#### 2.2 Tools OFA started (`Why::LeftByOfa` and `Why::Stray`)
- **Marker.** `processes::marker::mark` sets `OFA_TOOL_OWNER=<pid>:<start>` (this OFA's
  `Identity`) on the `Command` at the two spawn sites, so grandchildren inherit it. A marker value
  that does not parse is unknown, which means keep. There is no registry: a live server is always
  a child of the OFA that started it, so the process tree already says which tools are owned.
- **Tool table.** The marker alone never makes junk: a debug adapter passes it on to the user's
  debuggee and everything that spawns. A marked process counts only when `kinds::ofa_tool(argv0,
  name)` matches. The table is built from the commands `lsp/servers.rs` and `dap/adapters.rs`
  start, plus their known helpers (`rust-analyzer-proc-macro-srv`, `tsserver`,
  `typingsInstaller`, `gopls` workers), as one `macro_rules!` table.
- **`LeftByOfa`.** The marker names an `Identity` that is not alive now: no such pid, or another
  start time. That means an earlier OFA exited or crashed.
- **`Stray`.** The marker names this OFA, but the process is outside this OFA's process tree. A
  server's grandchild reparents away once the server dies or is killed on `Connection` drop.
- **Kept.**
  - A marker naming another live OFA. Its subtree is protected by 2.0 anyway, and a stray of it
    belongs to that OFA's own runs.
  - An unmarked child of OFA (a tool started before this change), which is kept by 2.0.

#### 2.3 Containers no open project uses (`Why::NoOpenProject`)
Linux only. It acts only while the `junk_docker` scope is armed (section 5), and never on a phone
run now.
- **Listing.** The units come from the same listing and inspection as the drawer's scan
  (`cleanup::docker` list + `running::complete`), with `DOCKER_HOST` or the current context
  resolved as the drawer does.
- **Every daemon must be seen.** Docker is skipped for the whole run (`docker_skipped:
  unconnected_daemon`, shown in the report) unless every Herdr daemon of this user in the listing
  is connected and verified in both looks. That means every distinct `HERDR_SOCKET_PATH` among
  live processes, and every `herdr` server process. A detached GUI's panes are invisible, and
  their projects' containers must not be judged unused.
- **Project.** A unit's project root is the Git work tree top that contains its folder, or the
  folder itself outside a work tree. It is found by walking up to `.git`, bounded, under `$HOME`
  only, with no network mount (the `in_work_tree` logic in `running.rs:612`). A monorepo with
  compose in `infra/` and a pane at the repo root is therefore open.
- **Candidates.** A unit is a candidate only when all of these hold:
  - it has a known project folder (`working_dir` normalised; `folder: None` means keep);
  - no member is `excluded` (keep labels, `docker_keep`, testcontainers, swarm, `auto_remove`);
  - no member is `wanted_up` (restart `always`/`unless-stopped`, `open_stdin`);
  - its youngest container has been up at least `MIN_UNIT_UPTIME = 30 min`;
  - its folder is not in `TaskWorktrees.active`, the worktree of an open OFA task;
  - no pane cwd of any connected local window is inside the project root, in both looks;
  - the project root is not `$HOME` or `/`, since a pane anywhere under them would decide it.

  See open question 4 for a stricter reading that takes only units whose `assess` gives `Orphaned`
  or `TaskEnded`.
- **Stop.** `cleanup/remove/stop.rs` gains a narrow `pub(crate) fn stop_checked(unit, host,
  docker, cancelled, still: impl Fn(&Unit) -> bool)`. `stop_with` becomes its caller, with
  `still_offered`. Junk passes "not excluded, not wanted up, project root still not open and every
  daemon still connected, by a fresh `PaneSets`". The re-list check (same containers, same start
  times) is shared unchanged.

### 3. The stop sequence (`junk/stop.rs`)
All targets go as one batch, so a run waits once and not once per process. Order is oldest start
time first, so a parent goes before its child. Killing a child first is what makes `nodemon`,
`cargo watch` or an `npm` script respawn it.
1. For each target, open a pidfd: `rustix::process::pidfd_open(pid)`. If the pid is gone, the
   outcome is `Gone`. From here every signal goes through the pidfd, so a reused pid can never be
   signalled.
2. Re-check each target through one fresh listing:
   - its start time equals the target's;
   - its uid and euid are OFA's;
   - the section 2.0 rules still pass;
   - for a process of a closed pane, its pane is still absent from a `PaneSets` no older than the
     run's second look.

   Any failure gives `Refused(reason)`, and that pidfd is closed.
3. Send `pidfd_send_signal(SIGTERM)` to each remaining target, in order. An EPERM gives `Failed`.
4. Wait once, up to `junk_term_secs` (default 10), polling every pidfd for readability (exit),
   cancellable every 250 ms. Each target that exits is `Stopped`.
5. Re-check the survivors as in step 2, in one listing. A failure gives `Refused`, and that
   process is left running.
6. Send `pidfd_send_signal(SIGKILL)` to each survivor and wait once, up to 2 s. Each is then
   `Forced`, or `Failed` if it still runs.

Without pidfd support (ENOSYS on kernels before 5.3), the run does not signal anything. It reports
`unsupported`, and there is no fallback, so there is no reuse race. Signals are never sent to a
group (`-pid`) or by name. Each run stops at most `MAX_PROCESSES = 50` processes and `MAX_UNITS =
10` container units, oldest first; the rest count as `left` with reason `cap`. The code is pure
over closures (`list`, `signal`, `wait_exits`), so tests need no real processes.

### 4. A run (`junk/run.rs`, `window/junk.rs`)
- **Entry.** `crate::window::start_junk_run(trigger, cx) -> Result<JunkStart, SkipReason>` on the
  UI thread:
  - It refuses unless at least one window has a verified local daemon (`no_local_peer`).
  - It refuses while a claim is held (`busy`), or while another junk run of this process is
    looking (a `static LOOKING: AtomicBool`).
  - It gathers the first `PaneSets` and the local pane cwds of every window, then moves to the
    background executor.

  It needs no drawer, takes no focus and opens nothing.
- **Sample 1, unclaimed.** List, then classify into a candidate set keyed by `Identity`, plus the
  junk units. This is read-only. If it is empty, the run ends here: nothing is claimed or
  recorded, and only `last_attempt` and `last_finished` are stamped. Most checks end at this step
  and block nothing.
- **Claim.** Only now: `run::claim(Start { kind: Processes, phase: Sampling, trigger, window:
  <first local window>, host: None })`. If another run claimed meanwhile, the job skips `busy`.
  The claim is held for about `SECOND_LOOK + junk_term_secs + 2 s` (about 72 s by default), and
  only when sample 1 found something.
- **Wait.** Wait `SECOND_LOOK = 60 s`, cancellable through the claim. Then gather the `PaneSets`
  again through a UI hop: `AsyncApp::update` reading the windows, no I/O.
- **Sample 2.** List and classify again. Junk is the intersection: the same `Identity` with the
  same `Why`. Any daemon whose boot id or connection changed between the samples drops all of its
  candidates. This is the "seen twice" rule; the phone's run now has it too.
- **Stop.** Set the phase to `Stopping`. Stop processes (section 3), then units, checking the
  claim's cancel flag between targets.
- **Settle.** `Outcome::Done` with `JobResult::Processes { stopped, forced, left, memory }`, where
  `memory` is the resident bytes of the stopped processes. `forced` and `memory` are new, with
  `#[serde(default)]`, so older records still read. Items are names only: `"vite (closed pane)"`,
  `"rust-analyzer-proc-macro-srv (left by OFA)"`, `"docker: shop"`. Each name goes through
  `processes::display` and `notifications::safe_text`, at most 64 chars. Never command lines, env or
  paths.
- **Empty runs.** A run whose second look or re-checks left nothing calls the new
  `RunClaim::discard()`: no record, so the history is not flooded every 15 min. It still stamps
  `jobs.processes.last_finished`.
- **Cancel.** The claim's flag (phone, `run::cancel`, window close does not apply) ends the run at
  its next check, recorded as `Cancelled` with what was already stopped.
- **Disk and process I/O** happen only on the background executor. The UI thread reads windows and
  shows the report.

### 5. Consent, config, state (shared with automatic file clean up)
- **Config `[cleanup]`** (fields sorted; old files parse unchanged):

  | key | type | default | bounds |
  |---|---|---|---|
  | `junk_docker` | bool | false | read only while `junk_every_minutes > 0`; Settings only |
  | `junk_every_minutes` | u64 | 0 (off) | 0 or 15..=10080; choices 15, 60, 360, 1440 |
  | `junk_term_secs` | u64 | 10 | 2..=60 |

  `deny_unknown_fields` means an older OFA refuses a file with these keys (as with the `auto_*`
  keys). Only keys that changed are written.
- **Junk has its own scope types**, so the file clean up's confirm paths compile and behave
  unchanged. `AutoScopes { .. }` literals sit in 15 files, and exhaustive `Scope` matches in
  `housekeeping/state.rs` (7) and `remote/cleanup_auto.rs` (9). Growing them would put a 743-line
  file and the Settings page into J1.
  - `config::JunkScopes { docker, schedule }` comes from `Cleanup::junk_scopes()`: `schedule` is
    `junk_every_minutes > 0`, and `docker` is `junk_docker && schedule`.
  - `config::JunkChange::{Docker(bool), EveryMinutes(u64)}` has `key`/`value`/`apply` like
    `AutoChange`, where 0 or false removes the key.
  - `housekeeping::state::JunkScope::{Docker, Schedule}`, `JunkConsent { docker, schedule }` and
    the `State` methods `junk_active`, `junk_not_confirmed`, `junk_to_confirm`, `grant_junk`,
    `phone_turn_on_junk` and `follow_junk_config` go in a new `housekeeping/state/junk.rs`.
  - The per-`Consent` steps they share with the file scopes move into small helpers on `Consent`:
    stamp and arm, the phone stamp test, disarm. The file methods call the same helpers, with no
    behaviour change and their tests unchanged. No trait is added.
  - `Scope::ALL: [Self; 3]` is left alone; this plan does not grow it.
- **State.** `housekeeping.json` gains `consent.processes: { docker: Consent, schedule: Consent }`
  and `jobs.processes: JobStamps`, both `#[serde(default)]`. `VERSION` stays 1:
  - The additions are optional and `State` ignores unknown fields.
  - An older OFA that rewrites the file drops `consent.processes`, which disarms junk clean up.
    That fails closed: the newer OFA then shows "not confirmed".
  - Bumping the version would make every existing file read as `OtherVersion` and never be
    written, which turns automatic file clean up off for everyone who downgrades.

  `JobKind::Processes` records already read in today's history. New `SkipReason` variants (sorted):
  `RunsAsRoot`, `Unsupported`. `lenient_skip` makes an older OFA read them as none.
- **Consent rules** (the same as auto plan section 7):
  - A scope acts only when its flag is on and it is armed.
  - Settings shows its confirm panel on every turn-on, then stamps and arms.
  - A phone confirms the first time that `Device.id` turns `Junk` on (nonce flow). Its stamp lets
    a later turn-on arm at once.
  - `JunkScope::Docker` is **Settings only**, like `Ssh`: `grant_junk`/`phone_turn_on_junk`
    refuse `Granter::Phone` (a new `state::Error::DockerSettingsOnly`), and a phone sending
    `docker: true` gets `403 docker_at_computer`.
  - Any turn-off disarms: Settings, the phone, `ofa config set`/`unset`, or a hand edit seen by the
    loop or a config reload. `follow_junk_config` runs in the same `state::update` as
    `follow_config`, in both hooks: the loop's check, and the Settings reload in
    `schedule::follow_config`.
  - `ofa config set`/`unset` compare the effective `[cleanup]` (whole-table values included) and
    refuse `junk_every_minutes` or `junk_docker` going from off to on, through `JunkScopes` next to
    the `AutoScopes` check in `config/edit.rs`: "Turn junk process clean up on in Settings > Clean
    up".
  - Changing the interval or `junk_term_secs` keeps `armed`.
  - Arming the state file by hand is circumvention, and the docs say so.

### 6. Schedule (`housekeeping/schedule/junk.rs`, hooks in `schedule.rs`)
- **Due.** `junk_due(read, scopes, every_minutes, now, since_launch)` uses the same `due()`, with
  `jobs.processes.last_attempt`, minutes instead of hours, and off unless `junk_active(..)
  .schedule`.
  - **Slack.** `last_attempt` is the check instant (`begin_at` stamps `check.now`,
    `schedule.rs:338-366`), and checks are at least `CHECK_EVERY` apart on the monotonic clock. A
    wall clock a little behind would still make `now >= last + 15 min` miss by a moment, and the
    run would slip to 30 min. So `junk_due` compares `now + TICK >= last + every` (30 s slack).
  - A 15-min interval therefore runs at every check, as the user asked.
  - The startup grace is the shared `STARTUP_GRACE` (10 min).
- **Check.** `check_with` evaluates files first, then processes, in the same check. Both may be due,
  but only one begins per check: a files job that began makes the processes job skip `busy`, and it
  retries at the next check.
- **Guards** for the processes job:
  - `busy`: a claim or `SCAN` is held;
  - `other_process`: the run lock is held;
  - `no_local_peer`;
  - `not_confirmed`;
  - `runs_as_root`;
  - `unsupported` (not Linux).

  Not guards:
  - `on_battery`: stopping junk saves power;
  - `drawer_open` and `countdown`: a file drawer does not race with process stops; the claim
    serialises runs.

  A skip is written as `jobs.processes.last_skip`, with the same "only when the reason changes"
  rule.
- **Run lock.** `begin_at` takes the shared run lock (`housekeeping.lock`), re-checks due under it,
  then the loop calls `window::start_junk_run(Trigger::Schedule)`. `started_at` stamps
  `last_attempt`, and the lock is held until `run_ended()` and the record is written, as for files.
- **Settings "Run now"** (and the phone's run now): `Trigger::RunNow`, a new trigger. Run now from a
  phone uses `PhoneRunNow { device_id }`. Both skip the interval and the grace and keep every other
  guard. Settings' Run now needs the schedule armed too, so a person who never confirmed cannot
  stop anything with one click (see open question 6).

### 7. Reporting
- **Toast** in the window that holds the run, or in the active window:
  - "Junk clean up stopped 3 processes (freed 1.2 GB) and 1 Docker project", or "… 2 left running"
    when some were refused or failed;
  - its Show action opens Settings > Clean up at the junk history.
  - No toast when nothing was found.
- **Desktop notification** through `post_company_alert`-style delivery with tag `cleanup:junk`,
  only when notifications are on and something was stopped.
- **History.** At most 20 records of kind `processes`, 50 names each (the existing caps). Shown in:
  - Settings (the last 5, then "Show all");
  - `ofa cleanup junk` and `ofa cleanup auto` (both kinds, as today);
  - the phone (the last 5).
- **Log.** `tracing::info!` per run: counts and reasons. A `debug!` per target with pid and name,
  never args.

### 8. CLI: `ofa cleanup junk [status] [--list] [--json] [--window]`
- Read-only. It never turns anything on and never starts a run (no `run` subcommand, as with
  `cleanup auto`). The state is app-global; `--window` is accepted per the shared contract.
- **`status`** (the default) prints:
  - `schedule`: `on`/`off`/`not_confirmed`;
  - `docker`: likewise;
  - `every_minutes`, `term_secs`, `next`, `last_attempt`, `last_finished`, `last_skip`;
  - `running` (`{id, phase, trigger}` while a junk run holds the claim);
  - `history` (kind `processes` only, at most 20, each with at most 5 names of at most 300 bytes);
  - `state_file`;
  - `platform` (`supported` or `unsupported`).
- **`--list`** adds `candidates`: one sample, classified, never signalled. Each has `pid`, `name`
  (bounded), `why` (`closed_pane:<kind>`, `left_by_ofa`, `stray`, `no_open_project`), `age_secs`
  and `memory`, with a note that a run looks twice and checks again. The listing runs in the app on
  the background executor, bounded to 5 s.
- Protocol: `CleanupOp::Junk { list: bool }` answers `Reply::Junk { status: Box<JunkStatus> }`. An
  older app answers `invalid_request` naming `junk` (exit 1). Exit 0 otherwise, and exit 1 when the
  app has no state directory, as for `cleanup auto`.
- Docs:
  - `docs/cli.md`: a new row. The `cleanup auto` row, which enumerates values, gains `run_now` in
    its triggers, `runs_as_root` and `unsupported` in its skip reasons, and `forced`/`memory` in a
    `processes` result.
  - The `--help` text.
  - The skill's command table. Its description is not changed, since it already names stopping
    containers no longer in use.

### 9. Phone (`remote/cleanup_junk.rs`, one arm in `remote/api/cleanup_routes.rs`)
- **`GET /api/cleanup`** gains optional `junk`:
  - `{every_minutes, docker}` for any paired phone;
  - `consent`, `next`, `last_skip`, `running` and the last 5 records only under `confirm_on_phone`
    behind the secret.

  It reuses the `ViewCache` pattern (3 s).
- **`POST /api/cleanup/junk`** with body `{every_minutes?: u64, docker?: false, confirm?: string}`:
  - Turning off, `docker: false` and an interval change apply at once.
  - `docker: true` gets `403 docker_at_computer`.
  - Turning on without this device's stamp gets `409 {confirm_needed, nonce, text: {stops: [...],
    never: [...]}, expires_in: 120}`. The repeat with `confirm` stamps `phones[device id]`, arms,
    and writes the key. It reuses `Nonces` and `confirm_text`'s pattern, moved to a shared helper
    if needed and not grown inside `cleanup_auto.rs`.
- **`POST /api/cleanup/junk/run`** with body `{}`:
  - It needs the junk schedule on and armed (`409 schedule_off`).
  - Its guards answer `409 busy | other_process | no_local_peer | not_confirmed | runs_as_root |
    unsupported`.
  - It covers processes only, never containers.
  - It answers `202 {"started": true, "second_look_secs": 60}`. The run claims, and gets its id,
    only when its first look found something, so the id shows up later in the `junk.running`
    field. A first look that finds nothing gives a run that ends with no record, and the phone
    shows "Nothing to stop" from `last_finished`.
- **Cancel.** The existing `POST /api/cleanup/auto/cancel {run}` cancels a junk run too: it is the
  same `RunId` space and `run::cancel`. The task checks that `cleanup_auto_cancel` does not require
  a window holder.
- **Gates.** Every POST goes through `confirm_gate` (403 `cleanup_disabled` unless
  `confirm_on_phone`) and then the secret gate. New `Cooldowns` slots are `junk` (settings) and
  `junk_run`, with the 30 s `COOLDOWN`, and a refused call gives its slot back.
- **Android.**
  - `CleanupJunk.kt` holds the models and parsing.
  - `CleanupJunkCalls.kt` holds the HTTP calls.
  - `CleanupJunkCard.kt` follows the pattern of `CleanupAutoCard.kt`: an interval radio list, a
    switch, Run now, Cancel while running, the last 5 runs, a read-only Docker line ("Docker:
    confirmed on the computer" or "off"), and the confirm dialog that shows the server's text.
  - Strings go in `values/strings.xml` and `values-vi/strings.xml`.

### 10. Settings (`settings_window/pages/cleanup/junk.rs`)
A "Junk processes" section on the Clean up page:
- the interval dropdown (Off, every 15 min, hourly, every 6 h, daily, custom minutes);
- the SIGTERM wait in seconds;
- a "Also stop Docker containers no open project uses" toggle, with its own confirm;
- Run now;
- "Show what would be stopped", the `--list` sample in a bounded list;
- the last 5 runs.

Turning a scope on opens the confirm panel listing what is stopped and what never is. The "not
confirmed" line has its own Confirm. A non-Linux build shows "Not supported on this platform" and
no controls. i18n goes in `settings.tsv` and `window.tsv`.

## AGENTS.md exception (add under "Command Line", after the 2026-12-25 entry)

- Exception (user decision 2026-12-25): junk process clean up stops processes
  without a dialog once it is turned on and confirmed (off by default). It is
  confirmed in Settings > Clean up, or on a phone the first time that phone
  turns it on; stopping Docker containers is a second switch confirmed only in
  Settings on the computer, which the phone may turn off but never on. OFA
  keeps the confirmations in its state file, any turn-off clears them, and
  `ofa config set` and config edits do not turn it on alone (editing the state
  file by hand is circumvention, not a supported way). It runs on the user's
  schedule, from Run now in Settings, or when the phone asks for a run now,
  which never stops containers. It is Linux only and covers this machine only.
  Junk is only: a process of a recognised kind (dev server, test runner, MCP
  server, Claude Code) left running by a pane that the daemon OFA is connected
  to no longer has; a language server or debug adapter (or its known helper)
  that OFA marked when it started it and that has left that OFA's process
  tree, or that an exited OFA left; and, once confirmed, a running container,
  up at least half an hour, whose compose project no open pane is in, judged
  only while every Herdr daemon of the user is connected. A process counts
  only when two looks a minute apart agree. It never signals a process of root
  or of another user, one that ignores hangups, one younger than ten minutes,
  one with or below a controlling terminal, one in or below an open pane, a
  Herdr daemon, any OFA or a terminal multiplexer, or one of a daemon OFA is
  not connected to, and never stops a container that a keep rule, label or
  restart policy keeps up. It never runs anything as root, through Polkit or with `sudo`,
  never removes containers, volumes or images, signals exact processes only
  (never a group or a name), checks pid and start time again right before each
  signal, and sends SIGTERM, waits, then SIGKILL. There is no countdown: each
  run is kept in a bounded history (`ofa cleanup junk`) and says what it
  stopped in a toast and the history, and in a desktop notification when
  notifications are on. The phone may turn it on and off, change the interval,
  start a run now and cancel a run, behind `phone_cleanup = confirm_on_phone`
  and the secret.

The 2026-12-25 file clean up exception keeps "This feature never stops containers; junk process
clean up has its own exception." The 2026-11-29 phone exception ("Docker volumes and containers
still confirm on the computer") stays true because the Docker scope is confirmed only on the
computer.

## Behaviour examples
- Schedule on at 15 min, confirmed in Settings. A pane running `vite` is closed at 10:02. At the
  10:15 check the process is 13 min old and the pane is absent in both looks: SIGTERM, it exits.
  Toast "Junk clean up stopped 1 process (freed 310 MB)".
- The same, but the pane was closed at 10:14. Age counts from the process start, not from the pane
  close. A vite that started at 09:00 is stopped by the 10:15 run, after the 60 s second look. A
  vite started at 10:12 is too young at 10:15 and waits for the 10:30 run.
- The GUI is detached from the session that ran the pane (no window connected). The process's
  socket has no connected daemon, so it is kept.
- OFA reconnects to the daemon during the 60 s second look (boot id unchanged, but the connection
  dropped): that daemon's candidates are dropped from this run.
- An MCP server ignores SIGTERM: SIGKILL after `junk_term_secs`. The record says "forced 1".
- The pid of a stopped target is reused between the looks: the start time differs and the pidfd
  check refuses. Reported as left (`changed`).
- The phone turns junk on for the first time: confirm screen on the phone, then on. The phone sends
  `docker: true`: refused, "Turn Docker stopping on in Settings > Clean up on the computer".
- `ofa config set cleanup.junk_every_minutes 15` is refused, and `0` works and disarms.
  `junk_every_minutes = 60` set by hand with no stamp does nothing, and Settings says "not
  confirmed".
- A files job and the junk job are due at the same check: files runs, junk skips `busy` and runs
  15 min later.

## Tests (deterministic, topic files)
- `junk/tests/kinds.rs`:
  - every kind row matches;
  - bare `node`, `python`, `npm` (no dev script) do not;
  - every never-list name wins over a matching argv;
  - names with control characters.
- `junk/tests/facts.rs`:
  - `stat` with spaces and parens in `comm`;
  - `tty_nr` 0 and non-0;
  - `SigIgn` hex with and without SIGHUP;
  - `Uid` real/effective;
  - environ with missing, empty, duplicate and oversized keys;
  - non-UTF-8 values read as unknown.
- `junk/tests/panes.rs`:
  - strict socket mapping (default and named session, unknown socket, empty socket, client vs API
    socket names);
  - a disconnected, unverified or other-boot endpoint is left out.
- `junk/tests/classify.rs`, one test per rule in section 2:
  - an open pane by id;
  - an open pane via an ancestor;
  - reparented to 1 with an open pane id (kept);
  - an unknown daemon;
  - a detached GUI;
  - uid or euid differs;
  - runs as root;
  - a tty;
  - nohup;
  - younger than `MIN_AGE`;
  - Herdr and every OFA and their descendants, including the children of an OFA started from a
    pane that later closed (a `claude`, an MCP server and `cargo test`, all of a recognised kind
    with a closed pane id);
  - a descendant of a tty holder, `tmux` or `code` kept;
  - a process reparented to a `systemd --user` subreaper is still judged, because `systemd*`
    never protects descendants;
  - marker of a live other OFA, a dead OFA, a bad marker;
  - `Stray` only outside this OFA's tree; a server's live grandchild is kept;
  - a marked process outside the tool table (the debuggee of a debug adapter, its daemon) is
    kept;
  - an unmarked OFA child kept;
  - the two-sample intersection;
  - a boot change drops candidates.
- `junk/tests/stop.rs`, with fake closures:
  - TERM exit;
  - TERM timeout then KILL;
  - start time changed before TERM and before KILL;
  - uid changed;
  - EPERM;
  - ENOSYS reports `unsupported` and signals nothing;
  - cancel before TERM and during the wait;
  - one batch: a single wait for all, oldest (parent) first;
  - the caps;
  - never a group (the fake refuses pid ≤ 0).
- `junk/tests/docker.rs`:
  - `folder: None`, `$HOME` and `/` kept;
  - `excluded`, `wanted_up` and `docker_keep` kept;
  - up less than 30 min kept;
  - a folder in `TaskWorktrees.active` kept;
  - a pane at the work tree top kept when compose sits in `infra/`;
  - any socket or `herdr` server not connected skips Docker for the run;
  - `stop_checked` refuses when the containers or start times changed, or when a pane opened in
    the project after the scan.
- `cleanup/remove/tests/stop.rs` (existing): the drawer's `still_offered` path is unchanged.
- `processes/tests/marker.rs`:
  - parse round trip;
  - `mark` sets only the one key;
  - the tool table covers every command in `lsp/servers.rs` and `dap/adapters.rs` (compared with
    those lists, not a count).
- `housekeeping/tests/junk_consent.rs` and `state.rs` (extend):
  - `JunkScope::Schedule` granted by Settings or a phone;
  - `JunkScope::Docker` refused for a phone;
  - `follow_junk_config` disarms both, in the same update as `follow_config`;
  - the existing file-consent tests are unchanged and green after the `Consent` helpers move;
  - a version-1 file without `processes` reads as not confirmed;
  - an older-shape rewrite drops consent (simulated) and fails closed;
  - new skip reasons are read leniently;
  - `JobResult::Processes` without `forced`/`memory` reads.
- `housekeeping/tests/junk_due.rs`:
  - minutes boundaries;
  - a 15-min interval is due at a check that comes 15 min minus 1 s of wall clock after the last
    attempt (the `TICK` slack), and not due 1 min after;
  - grace;
  - off when not armed;
  - one begins per check when both are due;
  - battery ignored;
  - the guards' order.
- `housekeeping/tests/run.rs` (extend):
  - `discard` records nothing;
  - a cancelled junk run records `Cancelled` with what it stopped;
  - an empty first look claims nothing.
- `config/tests/cleanup.rs`, `control/tests`:
  - the bounds;
  - `ofa config set` refusals, including the whole-table value;
  - `cleanup junk` output with and without `--list`, and `--window`;
  - protocol round trip;
  - an older app's `invalid_request`.
- `window/tests/junk.rs` (gpui):
  - `start_junk_run` refuses without a local peer or with a held claim;
  - it gathers `PaneSets` from every window, not only the active one;
  - no focus change, no drawer;
  - toast only when something was stopped.
- `remote/tests/cleanup_junk.rs`:
  - Off / Ask / `confirm_on_phone`, the secret, cooldown and give back;
  - the first-enable 409 and nonce;
  - a Settings stamp alone still gets 409;
  - same device arms at once;
  - `docker: true` gets 403 and `docker: false` disarms;
  - run now never includes containers, and `schedule_off`;
  - cancel by run id with no window holder;
  - the visibility of the `junk` field.

## Manual QA (not done)
- [ ] Start `npx vite` in a pane, background it with `&` and `disown`, close the pane, wait 10 min
  plus a check: stopped, toast, `ofa cleanup junk` history.
- [ ] The same with `nohup`: kept. A `tmux` server started from a closed pane: kept.
- [ ] Close OFA with rust-analyzer running a proc-macro server, `kill -9` OFA, relaunch with junk
  on: the leftover is stopped after the grace.
- [ ] Docker: a compose project with no pane in its folder, Docker confirmed: stopped. With
  `restart: always`: kept. A pane opened in the folder: kept.
- [ ] Phone: first enable confirms, run now (no containers), cancel. Light and dark screenshots of
  the card and of the Settings section.
- [ ] `just lint-linux` and `just lint-windows` (the feature compiles out to "unsupported").

## Risks
- **Killing something wanted.** Mitigations:
  - the recognised-kinds allowlist and never-list;
  - the open-pane rule through env and ancestors;
  - the unknown-daemon keep;
  - the minimum age and two looks;
  - the nohup keep;
  - the re-check before each signal;
  - SIGTERM first;
  - the caps and the history.

  The remaining case: a dev server the user wanted to outlive its pane without `nohup`.

  Accepted because it fails closed: a wrapper that is no kind (`concurrently`, `turbo`, `nx`, a
  plain `node dev.js`) shields the dev servers below it, as does any live process started in a
  pane, so those trees are never cleaned.
- **Pid reuse.** pidfd removes it. Kernels without pidfd (before 5.3) report `unsupported` and
  signal nothing.
- **Pane ids across `pane_move`.** If Herdr gives a moved pane a new id, its processes keep the old
  one in their env.
  - Processes still under the pane's shell are kept by the Herdr-daemon and tty ancestor rules.
  - Only a reparented, tty-less process of a moved pane would look orphaned.

  J2.T6 checks Herdr's behaviour. No Herdr checkout is on this machine, so it uses a sandboxed live
  test (`just test-live`), and never modifies Herdr. If ids change, it adds a test and proposes a
  rule (for example, keep any process whose `HERDR_WORKSPACE_ID` is still open) before J4.

  **Finding (J2.T6, Herdr 0.9.5, sandboxed live test `pane_ids_across_moves_and_background_panes`
  in `herdr-client/tests/live/pane_ids.rs`):**
  - A move between tabs of one workspace (`pane move <id> --tab <tab>`) keeps the pane's id.
  - A move to another workspace (`--new-workspace`) lists the pane under a new id (`w1:p2` became
    `w2:p1`), and the old id is gone from the snapshot. Its processes keep the old
    `HERDR_PANE_ID`. A `HERDR_WORKSPACE_ID` rule would not help: the workspace id changes too, and
    the old workspace may close.
  - A snapshot lists the panes of background tabs and workspaces, so a background pane never looks
    closed.

  **Rule added in J2.T6:** a pane id held by any process running below a Herdr daemon (its
  ancestor chain reaches a `herdr*` process; a broken chain counts) is open, whatever the snapshot
  calls the pane now. A moved pane's shell still runs below the daemon with the old id, so its
  detached children are kept; when a pane really closes, Herdr ends its shell and only orphans
  hold the id. The rule only keeps more. Tests: `a_pane_id_still_held_below_herdr_is_open` and
  `a_pane_id_held_only_by_other_orphans_stays_closed`. Left open: a moved pane whose shell exited
  while a detached child it started still runs would look closed; that child was started without
  a terminal holder and outlived its shell, the same case as the remaining risk above.
- **Docker.** Stopping loses in-memory state. It is a Settings-only second switch, honours the keep
  rules and restart policies, and never removes anything.
- **Herdr env format change.** Missing keys mean keep, so the feature quietly finds nothing. The
  check covers it (a test pins the keys).
- **Reading `/proc/*/environ`** of every same-user process every check. It is bounded, done off the
  UI thread, and only the three keys are kept.
- **Downgrade** drops processes consent (fails closed) and refuses the config file with new keys
  (`deny_unknown_fields`), as with the `auto_*` keys. Changelog body.
- **Phone consent.** The server cannot prove the confirm screen was shown, the same as for file
  clean up.

## Open questions (only the user can answer; defaults in brackets)
1. **Recognised kinds.** Do orphans of closed panes count only for the kinds table (dev servers,
   test runners, MCP servers, Claude), or for any process of a closed pane except the never-list?
   [Only the table.]

   Concrete case on this machine: status-bar helpers and two `node` monitors started from a pane
   run detached (pid 1, no tty, no `nohup`). Their pane is open today, so they are kept either
   way. Once that pane closes, the table keeps them, but "any process" would stop them.
2. **Detached on purpose.** Is a process of a closed pane that ignores hangups (`nohup`) junk?
   [No, keep it.]

   Note that the helpers above were detached without `nohup`, so this rule alone does not protect
   them. Question 1 decides their fate.
3. **Busy-hung tools.** Should a language server that runs but stops answering also count, which
   needs new timing in `lsp/`/`dap/`? [No for v1. Hung means no live connection owns it, or an
   exited OFA left it.]
4. **Docker reading.** Literal: any running compose project whose folder no open pane is in, minus
   keep rules and restart policies. Strict: only units the drawer already offers as `Orphaned`
   (folder gone) or `TaskEnded`. [Literal, behind its own Settings-only switch, default off.]
5. **Interval bounds.** The default is 15 min, every check, as the user already chose. Are the
   longer choices and bounds wanted? [Choices 15 min, hourly, 6 h, daily; bounds 15 min to 7 days.]
6. **Run now in Settings.** Should it need the schedule confirmed first, or work alone with a
   confirm dialog each time? [It needs the schedule confirmed.]
7. **Phone run now and containers.** [Never stops containers, matching the 2026-11-29 exception.
   Containers are stopped only by scheduled and Settings runs.]

## Phases and tasks

| Task | Files | Work | Done when | Done command | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| J1.T1 (base `4d1192b9`) | `config/cleanup.rs`, `config.rs` (re-exports; `OptionAsAlt` moved to new `config/option_as_alt.rs` to stay under 1,000 lines), `config/edit.rs`, `cleanup/auto.rs` (the refusal errors), `config-gpui.example.toml`, new `config/tests/cleanup_junk.rs` | three keys and bounds; `JunkScopes`, `JunkChange`; effective-table refusal beside the `AutoScopes` one; `AutoScopes`/`AutoChange` untouched | config and CLI refusal tests, including the whole-table value | `cargo test -p ofa --locked -- config::tests::cleanup_junk config::tests::cleanup_auto control::tests` | high | sonnet high | opus medium |
| J1.T2 (base `4d1192b9`) | `housekeeping/state.rs` (`Consent` helpers, fields), new `housekeeping/state/junk.rs`, `housekeeping.rs`, the skip-reason arms in `remote/cleanup_auto.rs` and `control/client/cleanup/auto.rs`, new `housekeeping/tests/junk_consent.rs` | `JunkScope`, `JunkConsent`, `consent.processes`, `jobs.processes`, Settings-only Docker (`DockerSettingsOnly`), new `SkipReason`s, `JobResult::Processes { forced, memory }` with serde default, `VERSION` unchanged; `Scope` untouched | junk consent and state tests, including the old-shape file and the lenient reads; file consent tests unchanged | `cargo test -p ofa --locked -- housekeeping::tests::state housekeeping::tests::consent housekeeping::tests::junk_consent` | critical | opus medium | opus high + advisor |
| J1.T3 (base `4d1192b9`) | `housekeeping/run.rs`, `housekeeping.rs` (`Trigger::RunNow`, one arm each in `control/{client,protocol}/cleanup/auto.rs`, `settings_window/pages/cleanup/view.rs`, `window/cleanup_drawer/{auto,removal}.rs`), new `housekeeping/schedule/junk.rs`, `schedule.rs` hooks, `remote/pump.rs` (`attempted_at` kind), `settings_window/pages/cleanup.rs` (boxed `State`), new `housekeeping/tests/{junk_due,junk_run}.rs`, new `window/cleanup_drawer/tests/run_now_trigger.rs` | `Phase::{Sampling, Stopping}`, `RunClaim::discard`, `Trigger::RunNow`, `junk_due`, junk guards, one job begun per check, run lock shared | due/run tests; `schedule.rs` stays under 700 lines | `cargo test -p ofa --locked -- housekeeping::tests` | critical | opus medium | opus high |
| J2.T4 (base `70b4913c`) | new `processes/marker.rs`, `lsp/connection.rs`, `dap/connection.rs`, `processes/tests/marker.rs` | the marker at both spawn sites; no registry | marker tests; LSP/DAP tests unchanged | `cargo test -p ofa --locked -- processes::tests lsp:: dap::` | high | sonnet high | opus medium |
| J2.T5 (base `70b4913c`) | new `junk.rs`, `junk/kinds.rs`, `junk/facts.rs`, `junk/tests/{kinds,facts}.rs`, root `error.rs`; `lsp/servers.rs` + `lsp.rs` (`server_commands`), `dap/adapters.rs` (`for_type` searches a table) + `dap.rs` (`adapter_commands`), `processes.rs` (`identity` `pub(crate)`), the refusal errors moved from `cleanup/auto.rs` to `junk::Error` (`config/edit.rs`, `config/tests/cleanup_junk.rs`) | kinds and OFA-tool tables (macro, keep-sorted), never-list (self-only and descendant parts), `/proc` parsers, `ProcFacts` from sysinfo with `environ`/`user` | kinds and facts tests | `cargo test -p ofa --locked -- junk::tests::kinds junk::tests::facts` and `just lint-linux` and `just lint-windows` | high | opus medium | opus high |
| J2.T6 (base `70b4913c`) | new `junk/panes.rs`, `junk/classify.rs`, `listening_ports.rs` (`client_socket` `pub(crate)`), `junk/tests/{panes,classify}.rs`, new `herdr-client/tests/live/pane_ids.rs` | strict `PaneSets`; section 2 rules incl. ancestor protection; the two-sample intersection; check whether pane ids survive `pane_move` (sandboxed live test) | every rule has a test; `pane_move` finding written into this plan | `cargo test -p ofa --locked -- junk::tests::panes junk::tests::classify listening_ports::tests` | critical | opus high | opus high + advisor |
| J3.T7 (base `70f16660`, **done 2026-12-29**; `just lint-windows` deferred to the release gates) | new `junk/stop.rs`, `junk/tests/stop.rs` | batched pidfd stop sequence (parents first, one wait), re-check before TERM and KILL, ENOSYS reports `unsupported`, caps, cancel | stop tests | `cargo test -p ofa --locked -- junk::tests::stop` and `just lint-linux` and `just lint-windows` | critical | opus high | opus high + advisor |
| J3.T8 (base `70f16660`, **done 2026-12-29**; units judged by the outermost work tree under `$HOME`; the live listing is J4's) | new `junk/docker.rs`, `cleanup/remove/stop.rs` (`stop_checked`), `junk/tests/docker.rs` | junk units (work-tree project, min uptime, active tasks, every daemon connected); the narrow checked stop; drawer path unchanged | docker tests; existing stop tests green | `cargo test -p ofa --locked -- junk::tests::docker cleanup::remove` | critical | opus high | opus high + advisor |
| J4.T9 (base `15f2a7d0`, **done 2026-12-29**; the toast has no Show action until J5 adds the Settings section) | new `junk/run.rs`, new `window/junk.rs`, `app.rs`/`schedule.rs` hook, `window/tests/junk.rs`, `i18n/vi/window.tsv` | entry, unclaimed first look, claim, second look with UI hop, batched stop, settle/discard, toast and notification, loop start | gpui run tests | `cargo test -p ofa --locked -- window::tests::junk junk::tests housekeeping::tests` | critical | opus high | opus high + advisor |
| J5.T10 (base `087bf6ad`, **done 2026-12-29**; history is the shared recent clean ups list, the "would stop" list is J5.T11's `--list`; screenshots not taken, no desktop session here) | new `settings_window/pages/cleanup/junk.rs`, `pages/cleanup.rs` hook, `i18n/vi/settings.tsv` | section, confirm panels (`Junk`, `JunkDocker`), not-confirmed line, Run now, the list, history | page test; screenshots | `cargo test -p ofa --locked -- settings_window` | high | sonnet high | opus medium |
| J5.T11 (base `a2ce5637`, **done 2026-12-29**; `why` is `closed_pane` with a separate `kind`, Docker entries are `{"what": "docker"}`; the request has one 10 s bound for the read and the look) | new `control/{protocol,server,client}/cleanup/junk.rs` + tests, `control/client/help.rs`, `docs/cli.md`, `docs/user-guide.md`, `skills/ofa-browser/SKILL.md`, `AGENTS.md` | `ofa cleanup junk [status] [--list]`, docs, the exception text above | protocol/client tests; `git diff --check` | `cargo test -p ofa --locked -- control::tests` and `git diff --check` | high | sonnet medium | opus medium |
| J5.T12 (base `9ac8dac7`, **done 2026-12-29**; a refused run reuses the auto route's codes, so no local peer is `not_local`; Settings and phone run now also refuse root and other platforms in `start_junk_run`; no advisor pass, none available in this session) | new `remote/cleanup_junk.rs`, `remote/api/cleanup_routes.rs`, `remote/cleanup.rs` (`Cooldowns` slots), `remote/tests/cleanup_junk.rs`, `docs/remote.md` | GET field, settings/run routes, nonce, Docker refusal, cancel through the auto route | phone route tests | `cargo test -p ofa --locked -- remote::tests::cleanup_junk remote::tests::cleanup_auto` | critical | opus high | opus high + advisor |
| J6.T13 (base `12530134`, **done 2026-12-29**; the calls live in `Api.kt` and reuse `AutoCallGate`, so there is no `CleanupJunkCalls.kt`; the confirm reuses `AutoConfirmDialog`, which reads `stops`; screenshot not taken, no device here) | new `android/.../remote/CleanupJunk.kt`, `CleanupJunkCalls.kt`, `CleanupJunkCard.kt`, the cleanup screen hook, `values{,-vi}/strings.xml` | card: interval, switch, Run now, Cancel, history, Docker line, confirm dialog | builds; screenshot | `cd android && ./gradlew assembleDebug` and a screenshot | high | sonnet high | opus medium |

Notes left by J1 for later tasks:
- J4.T9 replaces the interim loop arm in `schedule::install` (a begun Processes job starts nothing and stamps nothing until `window::start_junk_run` exists) and writes `jobs.processes.last_finished` at the end of every run, a discarded one included.
- J4.T9 adds the test "an empty first look claims nothing", deferred from J1.T3.
- J5.T10 and J5.T12 call `State::follow_cleanup` (not only `follow_config`) in the Settings and phone turn-off paths: `settings_window/pages/cleanup.rs` around `:421`/`:441` and `remote/cleanup_auto.rs` around `:537`/`:556`.
- J5.T11 updates the `docs/cli.md` enumerations: the `run_now` trigger, the `runs_as_root` and `unsupported` skips, the `sampling` and `stopping` phases, and `forced`/`memory`.
- Junk guard order as built: busy, no local peer, runs as root, unsupported, not confirmed; another OFA holding the run lock is found when the job begins. While the loop still holds the lock of a run it started, a due job skips `busy`.

Notes left by J2 for later tasks:
- The tool table is not a hand-written list: `kinds::ofa_tool` matches the commands `lsp::server_commands()` and `dap::adapter_commands()` return, plus a keep-sorted `TOOL_HELPERS` list (`rust-analyzer-proc-macro-srv`, `tsserver`, `typingsInstaller`), so a new server or adapter is covered when it is added. It reads the argv, not only argv0: an interpreter-run command matches by its script or `-m` module, so `python3 -m debugpy.adapter` is a tool and the `python3` program it debugs is not. Its coverage test lives in `junk/tests/kinds.rs`, beside the table, not in `processes/tests/marker.rs`.
- Keep-rules (the never-list) match any of the kernel name, argv0's basename (a login shell's leading `-` dropped) and the executable's basename; kinds and tools match the command line only. A process that rewrote its title into one argument (`npm run dev`, `npm exec <pkg>`) is split on spaces before matching.
- Session holders match by prefix where their real names carry a suffix: `tmux*` (the server is `tmux: server`), `sshd*` (OpenSSH 10 runs `sshd-session`), `screen*` and `SCREEN`, `zed*` (`zed-editor`), `code*` and `codium*`, `emacs*`, `zellij*`. When a process's names hit both reaches, protecting its descendants wins. The argv parsing lives in `junk/command.rs`, so `kinds.rs` keeps the tables.
- `McpServer` path segments count only right after `node_modules` (and its scope), not any folder of a project path. `npx`, `npm exec`, `pnpm dlx`, `uvx` and `bunx` running an MCP package count.
- A marked process is judged only by the mark rules: a marked `vite` with a closed pane's variables is kept.
- `ProcFacts` reads uid/euid from `/proc/<pid>/status`, not sysinfo's user (so `with_user` is not refreshed), and adds `with_exe` for the keep-rules. Off Linux nothing in `/proc` is read and every process is kept.
- `classify` returns `junk::Error::{RunsAsRoot, OwnProcessUnlisted}`; J4.T9 maps them to the skip reasons. `Candidate` carries the `DaemonKey` (client socket and boot) of a closed pane's daemon, and `intersect` compares whole candidates, so a daemon restart between looks drops its candidates.
- `PaneSets` keeps a daemon that two windows showed with different boots as unknown for `ClosedPane`, while its pane ids still protect through `any_open`.
- J4.T9 builds each `panes::Endpoint` from one window's live connection only: `verified` is "status `Connected` and `local_daemon_peer`", and `view` is `View::of` that connection's current snapshot, never a snapshot kept from a connection that dropped.
- J4.T9 adds a connection generation to `panes::DaemonKey` (bumped on every reconnect of a window's endpoint), so a reconnect on the same boot between the two looks drops that daemon's candidates, as a boot change does now.
- Candidates are keyed by `facts::ProcKey` (pid and start ticks from `/proc/<pid>/stat` field 22), not by `Identity`, whose seconds add a boot time that can move between listings; J3.T7's re-check compares ticks too. `read_proc` reads the stat again after the status and drops both when the ticks changed; a pid reused between the listing and those reads is caught by J3.T7's fresh listing and pidfd.
- A closed pane's process is kept when a live process above it carries a pane id (any pane's: a supervisor started from another pane may run it) and is neither junk itself nor a self-only never-list name; a subreaper without pane variables (`systemd --user`) does not protect (a GUI app or a supervisor that outlived the pane). `turbo`/`concurrently` trees are kept by this, by decision. The never-list also protects the descendants of GUI editors and IDEs (`cursor*`, `windsurf*`, JetBrains launchers) and supervisors (`pm2`, `PM2*`, `supervisord`, `forever`, `overmind`, `foreman`).
- An argument cut at 512 characters ends in `…`: no exact or suffix rule matches it, and a cut program or package word reads as no program, so no prefix rule matches its start either. The never-list also reads argv0's first word whole, for rewritten titles such as `PM2 v5.3.0: God Daemon (…)`. `read_proc` compares stat field 4 with the listing's parent; a mismatch (a reused pid) makes every `/proc` fact unknown. A process without a parent other than pid 1 counts as protected.
- J3.T7's re-check before each signal reruns `classify` over a whole fresh listing (with a fresh `PaneSets`), not a per-process check: the ancestor rules and the held pane ids need the whole listing.
- Start times come from sysinfo (boot time plus ticks), and the boot time it reads can move by a second between listings. `classify` therefore finds this OFA by pid, compares a mark with a listed process allowing two seconds, and keeps a marked tool whenever an OFA runs at the mark's pid.

Order:
1. J1.T1, then J1.T2, then J1.T3.
2. J2.T4 and J2.T5 in parallel with J1.
3. J2.T6 after J2.T5.
4. J3.T7 and J3.T8 after J2.T6.
5. J4.T9 after J1.T3 and J3.
6. J5.T10-J5.T12 after J4.T9.
7. J6.T13 after J5.T12.

Every task runs `just format` and `just ci` after its focused command. The cfg-gated tasks (J2.T5,
J3.T7, J3.T8, J4.T9) also run `just lint-linux` and `just lint-windows`. Per the user's rule, the
full test suite runs once, after all tasks.

Phases check: every row has an id (J1.T1-J6.T13), its files, a done criterion, a done command, a
severity, and a worker and reviewer model with effort. Each new Rust module is planned under 450
lines, and no existing file crosses 1,000.
