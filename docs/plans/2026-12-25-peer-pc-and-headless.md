Status: plan reviewed 2026-12-27

Plan review: three rounds; round 3 found no blocking issues, and its high items and notes are folded
in (see "Review round 3 notes"). Drafted at develop 4d1192b9. User decisions of 2026-12-27 are folded
in; the other questions use their defaults. H0 spike done 2026-12-28 (go, with 3 blockers folded
into H3/H4; results in `docs/plans/2026-12-28-h0-results.md`). Apart from that spike, no code,
builds or tests have run for this plan.

# A. One PC app controls another PC app (unified with the phone)

Exists: ~100 phone routes (`remote/api.rs`), jobs answered on the UI thread (`remote/pump.rs`),
pairing/tokens (`remote/devices.rs`), Host check (`api.rs:352`), cross-host routing through Herdr
over SSH (`pump.rs:305-330`, `remote/tasks.rs:429`), webview tabs (`browser.rs`), `ssh -L`
forwards (`port_forward.rs`), host-key trust, `ureq`, keyring helpers.
Missing: a desktop client for another OFA; the Host check requires port == settings.port (an SSH
forward on another local port is refused); no place to keep a peer token.

Recommended option A1: the desktop pairs with the peer's remote API like a phone (one contract).
- P1 Host check accepts a loopback IP literal on any port (`remote/api.rs`, `remote/tests/host_forward.rs`).
- P2 `remote/peer/`: store (URL + token, 0600 file in the state dir), off-thread `ureq` client; a
  "Remote PCs" row in `menu/devices/host_menu/` that starts a `port_forward` to the peer's loopback
  bind and opens the peer's PWA in a browser tab; `ofa remote peers` (control protocol/server/client,
  `docs/cli.md`); tests in `remote/peer/tests/`.
- P3 `kind` (`phone` default | `peer`) in `remote-devices.json`, listed separately; per-kind
  permissions in `remote/config.rs` (optional keys: the file rejects unknown keys).
- P4 native panels (tasks, claude-swap, cleanup) reading a peer source, one panel per PR.
Rejected: A2 `ssh host ofa <cmd>` (dialogs open on an unattended screen), A3 SSH stdio bridge
(bypasses pairing).
Security: a peer token on a desktop is readable by every agent of that user; keep `allow_approve`
off by default for peers. Transport: SSH forward to the peer's loopback. Windows: unsupported.

# B. Run at boot before login, still controllable

Exists: GPUI 0.3.10 headless Linux platform (`gpui_platform::headless()` / `linux(WindowingModes)`,
`App::request_windowing`), remote server watchdog. Remote answers need a `HerdrWindow`, so headless
keeps a non-drawing window.
Missing: a launch mode; a systemd user unit (packaging ships only binary/.desktop/icons); login
hand-off (a second instance skips the control socket, `control/server.rs:345`, and collides on the
remote port); Herdr detached only by process group (`daemon.rs:257`) — a unit cgroup would kill it.

Recommended B1: `ofa --headless` as a systemd user service with linger.
- P0 spike: `HerdrWindow` under the headless platform; remote screen/focus/type work; skip wry tabs.
- P1 `LaunchMode::Headless` (`cli/args.rs`, `app.rs`): remote server + control socket, no updater
  dialogs; watchdog keeps waiting while headless (`remote/boot_wait.rs`).
- P2 refuse dialog-needing actions while headless (typed `Failure`), tests `remote/tests/headless.rs`.
- P3 login hand-off: `app show` control request with display variables; `request_windowing` flow in
  `window_mode.rs`; a normal launch that finds a headless owner hands over and exits.
- P4 ship `ofa.service` to `share/systemd/user/` (`scripts/release/package-linux-distro.py`,
  `scripts/test_package_manifest.py`), `KillMode=process`, `After=network-online.target
  tailscaled.service`; Settings toggle + dialog; `ofa autostart status|enable`; docs.
- P5 manual cold-boot QA with linger.
Limits before login: keyring locked (Linear/Grafana/DB secrets fail), no ssh-agent (only
passphrase-less keys), encrypted homes not mounted (impossible), no pairing or computer-side
confirmations. macOS: LaunchAgent at login only. Windows: cannot.

## Decisions

User decisions 2026-12-25:
- A permissions: a paired PC gets exactly what a paired phone may do, including the AGENTS.md phone
  exceptions (one permission model). Record this as an AGENTS.md exception when A lands.
- A transport: SSH forward to the peer's loopback bind only (no direct Tailscale/LAN for peers).
- B before login: actions that need a confirmation on the computer are refused until login
  ("waiting for login"); viewing, terminal typing and dispatch still work.
- B at login: the headless instance becomes the window and keeps connections (request_windowing
  hand-off), not exit-and-relaunch.
- Defaults taken (not asked): peer token in a 0600 file in the state dir; first peer UI is the
  peer's PWA in a browser tab; OFA starts Herdr with KillMode=process; enabled from a Settings
  toggle that installs the user unit and shows the linger command.


## Scope update (user, 2026-12-25)

The goal is full parity: the phone can control and run every feature of a connected PC app, and a
PC app can control and run every feature of another device's PC app. Start with an inventory of
desktop features (menus, drawers, settings, `ofa` CLI commands) against what the phone API and the
peer channel expose, and plan the gaps by feature group. Destructive or outward actions keep the
confirmation rules of AGENTS.md and the recorded phone exceptions.

---

# Execution plan (2026-12-27, develop 4d1192b9)

Everything below was checked by reading the code at 4d1192b9. Sections A and B above stay as the
2026-12-25 record. Where they cite a stale path, the correction list wins.

## Corrections to sections A and B

- Host check: now `remote/api.rs:400` `host_allowed`, called from `api.rs:504` `host_permitted`.
  It still requires `port == settings.port`. `remote/tests/host_forward.rs` does not exist yet (new).
- The remote server binds **one** listener on `settings.bind` (`remote/pump.rs:772-774`,
  `http::bind`). When `bind` is a tailnet or LAN IP, nothing listens on loopback, so an SSH forward
  to the peer's loopback finds no server. P1 needs a second listener.
- Lockout (`remote/lockout.rs:31-44`) and the per-address cap (`http.rs:501`, `MAX_PER_PEER = 24`,
  keyed by `peer_key`) both key on the socket address. Every SSH-forwarded peer arrives from
  127.0.0.1, so all peers share one bucket, and any local process can fill it or lock it.
- `remote-devices.json` (`remote/devices.rs:27-38`) has no `deny_unknown_fields`, so an added `kind`
  field is ignored by older builds. An older build rewriting the file drops `kind` (the device
  becomes a phone again). A file that fails to parse loads as **no devices** (`devices.rs:138`).
- `remote/peer/`, `remote/boot_wait.rs` and `window_mode.rs` do not exist: they are new files.
- `LaunchMode` lives in `cli.rs:8`, not `cli/args.rs`. The platform comes from
  `gpui_platform::application()` (`app.rs:431`). Headless needs `gpui_platform::linux(WindowingModes)`.
- `control/server.rs:345` is now `install` at line 347: a second instance does not listen.
- `scripts/test_package_manifest.py` tests `update-manifest.py`, not the Linux packages. Package
  tests live in `scripts/release/tests/test_linux_distro.py`.
- gpui-pre 0.3.10 `App::request_windowing` (`gpui-pre-0.3.10/src/app.rs:1313`) **fails while any
  window is open**. The headless platform does open `HeadlessWindow`s
  (`gpui-pre-linux-0.3.10/src/linux/headless.rs:37`). `HerdrWindow` owns the Herdr connections
  (`window.rs:220` `endpoints`, `endpoint.rs:139` `ConnectionBridge`). So the login hand-off must
  close the headless window, switch modes and reopen, which drops and re-makes the Herdr
  connection. Herdr keeps the terminals. See Q12.
- The app already starts Herdr when the local socket is missing (`daemon.rs:43-67`, `herdr server`,
  detached by process group at `daemon.rs:257`). A boot unit makes this happen before login. See Q14.
- A systemd **user** unit cannot order itself after system units: `After=tailscaled.service` and
  `network-online.target` have no effect there. The app must wait for its bind address itself
  (H1, `remote/boot_wait.rs`).
- The PWA (`crates/ofa/assets/remote/app.js`, `tasks.js`) calls only 11 routes: overview, queue,
  decide, stop, agents, terminal, input, pair, unpair, tasks. "Peer PWA in a browser tab" therefore
  cannot reach parity on its own (Q7). After review round 1, P2 drops the PWA tab for peers
  altogether: the token would sit under a reused `127.0.0.1:LPORT` origin (review #18).
- File size limit pressure: `remote/api.rs` 930 lines, `remote/devloop.rs` 970, `remote/pump.rs`
  876, `remote/tasks.rs` 762, `remote/cleanup_auto.rs` 743. Every parity route would touch the
  `api.rs` router and the `Backend` trait (58 methods). Phase P0 makes room first.

## Refreshed gap list

Phone now: `none` = route and phone screen exist. `read-only` = the phone sees but cannot act.
`trigger` = `/api/command` opens a popup on the PC that the phone cannot see or finish.
`missing` = no route.

Peer now: **missing for every row**. There is no peer client. Terminal and agent rows already work
PC-to-PC when the other PC is added as an SSH device (Herdr over SSH, `pump.rs`, `remote/tasks.rs`).
After P3, every R/A/T/D/RC row is reachable through `ofa remote peer run` (D opens the peer's dialog;
RC asks for the controlling PC's GUI confirm). X rows
stay on their typed routes, and reach a peer through the GUI confirms of P5.

Class: RC destructive or outward, confirmed on the caller (user decision 2026-12-27, draft line E1);
R read; A act (not destructive); T act behind `allow_terminal` and the secret; X allowed by
a recorded AGENTS.md phone exception; D destructive with no exception (confirm on the computer);
O outward (leaves the machine: push, PR, network, installs); C credential or permission (a device
could raise its own rights); K production services; L desktop-local (meaningless remotely).

Changed since the inventory (c262979a): automatic clean up on the phone (`/api/cleanup/auto*`,
`CleanupAutoCard.kt`); claude-swap, /mods and /tutien commands (`/api/claude/commands*`,
`ClaudeCommandsSheet.kt`); agents grid (`/api/agents/peek`, `AgentGrid.kt`); quick assign
(`DispatchSheet.kt`); run modes (phone only); clean up of SSH devices in the desktop drawer
(`cleanup-remote-hosts`, the phone is still this-machine only). `docs/remote.md` drift (no close
command, no prompts) is still there.

| # | Feature | Phone now | Class | Plan |
|---|---|---|---|---|
| 1 | Terminal view, type, keys, scroll, click, scrollback | none (`/api/terminal*`, `/api/stream`) | T | done; peer: SSH device |
| 2 | Paste image, send file, clipboard | none | T/A | done |
| 3 | Layout: tabs, splits, focus, swap, resize, zoom, reopen, clear, font | none (`desk::ALLOWED`, 66 commands) | A | done |
| 4 | Focus workspace/tab/pane, rename tab | none | T | done |
| 5 | Close or duplicate a tab or agent | none (the phone confirms; existing behaviour) | X | done |
| 6 | Move pane, rename pane, rename workspace | missing | A | P4.A |
| 7 | Sessions: pick, new window, reconnect | partial (picking missing) | A | P4.A |
| 8 | Close workspace, close window, detach, quit | missing | RC | P4.A |
| 9 | New or open worktree | trigger | A | P4.B |
| 10 | Worktree notes | trigger | A | P4.B |
| 11 | Remove worktree | missing | RC | P4.B |
| 12 | Sidebar groups, copy mode, annotate, edit scrollback | missing | L | out of scope (phone has its own selection) |
| 13 | Explain selection | missing | A | P4.J |
| 14 | Agents list, status, focus, favourite, peek grid, chat, last reply, answer prompt | none | T | done |
| 15 | Claude activity, sub-agents | none | R | done |
| 16 | claude-swap, /mods, /tutien commands | none | X (2026-12-26) | done |
| 17 | claude-swap list, switch | none | A | done |
| 18 | claude-swap accounts | missing | C | refused remotely, Q5 |
| 19 | Agent message approval | missing | confirmation gate | P4.C (PC dialog; default, not asked) |
| 20 | Tasks, all verbs, quick assign | none | T/X | done |
| 21 | Task worktree tidy | route exists; opens the PC's dialog | D → RC | P4.B moves it to the remote confirm |
| 22 | Orchestrator board, inbox, retry, timeline, digest, cost by run | trigger | R/A | P4.C |
| 23 | Fan-out | missing | A (starts agents) | P4.C (beyond limits: PC dialog; default, not asked) |
| 24 | Autopilot queue, approve, reject, stop | none | `allow_approve` | done |
| 25 | Companies, routines, budgets, personas, org | read-only (`/api/overview`) | A | P4.C |
| 26 | Gates status / gate run, review verdict | read-only / missing | R / A | P4.C |
| 27 | Linear | none (phone's own key) | R | done |
| 28 | Review diff, line notes | none | R | done |
| 29 | Review against another revision | missing | R | P4.D |
| 30 | Notebook, lessons, checkpoints list/create/diff | none | A | done |
| 31 | Lessons edit | missing | A | P4.D |
| 32 | Checkpoint restore | missing | RC | P4.D |
| 33 | Commit | missing | A | P4.E |
| 34 | Push, create PR, PR comment/review, merge queue | missing | RC | P4.E |
| 35 | PR status, checks, log, merge, stack; security alerts | none | `allow_merge` / R | done |
| 36 | Clean up user-level on this machine, incl. automatic | none | X (2026-11-29, 2026-12-25) | done |
| 37 | Clean up on an SSH device from the phone | missing (desktop drawer has it) | X? | P4.F, Q11b |
| 38 | Clean up root, Docker volumes and containers | read-only (deliberate) | D | stays computer-only |
| 39 | Ports list, share | none | O (existing) | done |
| 40 | SSH port forward | missing | O | P4.F (PC dialog; default, not asked) |
| 41 | Health, processes | none | R | done |
| 42 | Kill processes | missing | RC | P4.F |
| 43 | Devices overview | trigger | R | P4.F |
| 44 | Teleport | missing | A | P4.F |
| 45 | Add or remove a device, host keys, WSL | missing | C | refused remotely, Q5 |
| 46 | Wake-on-LAN, keep awake, usage, cost | none | A | done |
| 47 | Theme presets / custom colours | none / missing | A | P4.G |
| 48 | Settings pages (sidebar, fonts, status bar, general, window, tabs, notifications) | missing | A | P4.G |
| 49 | Integrations, plugins, MCP, Linear, Discord, databases, scripts settings | missing | C (secrets) | P4.G non-secret toggles; secrets refused, Q5 |
| 50 | Popups: palette, find, keybindings, settings window, logs window | trigger | L | Q6 (no mirror); typed equivalents in P4 |
| 51 | Kubernetes, Argo CD, Grafana | missing | R / RC (k8s and Argo CD changes) | P4.H |
| 52 | Skills | missing | A | P4.H |
| 53 | Browser open, view a shared page | none | A | done |
| 54 | Browser navigate, back, text, screenshot, close | missing | A | P4.I |
| 55 | Code: open file, explorer, search symbol / edit | missing | R / T | P4.J |
| 56 | LSP, debugger | missing | L | out of scope |
| 57 | Repo scripts | missing | T (runs commands) | P4.J |
| 58 | Updates | missing | O (installs) | P4.K (PC dialog; default, not asked) |
| 59 | Logs, diagnostics | trigger | R (may hold secrets: S gate) | P4.K |
| 60 | Discord, db, assist, guard (CLI-only families) | missing | R/A/C | P3 classification; screens in P4.K only if cheap |
| 61 | Pair, unpair self, focus app | none | A | done |
| 62 | Revoke other devices, permission flags | missing (deliberate) | C | refused remotely, Q5 |
| 63 | Junk process clean up (dispatch row 18) | not built | X when recorded | out of scope; its phone control ships with row 18 |
| 64 | Run modes | phone only | – | n/a |

## Approach

1. **One contract.** A peer PC is a paired device of the remote API like a phone (A1), with
   `kind = peer`. It has the same permission flags (`allow_terminal`, `allow_approve`,
   `allow_merge`, `phone_cleanup`, secret) and the same phone exceptions. Transport: an SSH `-L`
   forward from the controlling PC to the peer's loopback listener only.
2. **The parity engine is a CLI relay**, not ~40 new routes. `POST /api/control` takes
   `{"args": ["routine", "run", "nightly"]}`: a bounded list of UTF-8 words, parsed by the real
   `cli::control` parser into a `ControlCommand`. Classified, it runs in the app process on a
   background thread through `control::client::dispatch` with an explicit caller-less `Context`.
   The answer is the command's `--json` output.
   - Why the CLI enum and not the socket `Request`: at 4d1192b9, 28 `cli/control/*` families map
     to only 19 socket `Request` names. Many families run inside the CLI process (`control/client.rs`
     `dispatch`: `local::timeline`, `verdict`, `gate_status`, `budget`, `guard`, `cost`, `retry`,
     `digest`, `persona`, `company`, `org`, `routine`, `assist`, `autopilot`, `remote`, `db`,
     `discord`, `notebook`, `processes`, `logs`, `diagnostics`, `skills`, `lessons`, `docs`,
     `message`). Relaying the socket `Request` would miss all of them.
   - Running `dispatch` covers both kinds. Socket-backed commands reach the app's own socket from
     the background thread.
   - An exhaustive `match` over `ControlCommand` gives each command a class, so a new CLI command
     fails to compile until it is classified. `ControlCommand::Run { name }` is classified by
     reusing `remote::desk::ALLOWED`, not a second table.
   - Typed routes are added only where a phone screen needs data the CLI output lacks, or where
     the CLI has no command yet.
3. **Relay classes:** `Read`, `Act`, `Terminal` (terminal gate), `RemoteConfirm(Action)` (user
   decision 2026-12-27, draft line E1), `ComputerConfirm` (opens the app's own dialog on the target;
   the answer says "confirm on <PC>"), `Refused(Reason)`.
   - **RemoteConfirm** covers the RC rows: close workspace, window, detach or quit; remove a
     worktree (and task tidy); restore a checkpoint; kill a process; push, create a PR, PR comment,
     review or queue; Kubernetes and Argo CD changes. The flow is two steps:
     1. **Ticket.** The first call answers `409 {"error":"confirm_required"}` with a ticket: id,
        target host name, the exact action text, and an expiry of 60 s. The ticket is single-use
        and bound to the device, the canonical parsed command, and the resolved target: worktree id
        and HEAD, PID plus start time, branch and SHA, k8s/Argo resource and generation. At most 4
        tickets are open per device. Unpair, flag-off and a `LoginState` change invalidate them.
     2. **Caller's confirm, then redeem.** The caller shows its own confirm naming the host and the
        exact text: the phone's dialog, or the controlling PC's window dialog (text bounded,
        control characters removed). It then repeats the call with the ticket in a separate JSON
        field, never as a CLI word. The target consumes the ticket atomically, runs every gate
        again, checks the secret header again, resolves the target again, and runs a
        `ConfirmedAction` as an in-process job (`remote/pump/jobs.rs` → `ops::run`).
        `ConfirmedAction` is **not** a socket `Request` variant or field, so the local socket,
        `ofa` flags, MCP and a forged `Via` cannot reach it (review #1).
     3. **Who may use it.** Only a token-paired, **approved** device (SSH-issued pairings start
        unapproved until a computer dialog after login, review #2). Only while `terminal_secret`
        is set (review #4). Only while `allow_remote_confirm` is on: a config key **plus** a
        state-file confirmation from a computer dialog, cleared by any turn-off, the same pattern
        as automatic clean up (review #3). Otherwise it falls back to `ComputerConfirm`. Before
        login it is refused with `waiting_for_login`, even with a ticket (default, Q13a).
   - **ComputerConfirm** stays for destructive or outward rows the user did not name: SSH port
     forward (40), updates (58), agent message approval (19), fan-out beyond the task limits (23),
     root and Docker volume or container clean up (38, deliberate). Default, not asked.
   - Actions covered by the earlier phone exceptions stay on their typed routes, which already have
     their ask/preview/confirm steps: `/api/cleanup/ask` and `/remove`, `/api/cleanup/auto*`,
     `/api/tasks/{id}/{cancel,retry,approve,limits,profile}`, `/api/claude/commands/{preview,send}`,
     `/api/tabs/close`, `/api/agents/close`. The relay refuses the matching CLI commands with
     `use_typed_route`. A peer confirms those in a GUI dialog on the controlling PC, then calls the
     typed route (P5).
   - An `ofa` flag never confirms (neither RC nor an exception), because every agent on the
     controlling PC can read the peer token. `ofa remote peer run` on an RC command opens the controlling
     app's GUI dialog.
   - Refused remotely: C rows (credentials, pairing others, permission flags, host keys); commands
     that write a local path (`browser screenshot PATH`, `diagnostics --output`, `guard check-push
     --config PATH`); commands that carry a secret (`discord token`); commands that depend on the
     caller's pane (`task spawn`, `task report`, `feedback`); `mcp`, `skill`, `help` (served
     locally by the caller instead).
   - `--repo PATH` must name a checkout the app has open, because the app's own working directory
     is not the caller's.
   - While headless before login, `RemoteConfirm`, `ComputerConfirm` and every phone-exception
     route are refused with `waiting_for_login`. The only exception is the automatic clean-up
     schedule (H2, Q13).
4. **Shared append files** are serial merges: `android/app/src/main/res/values/strings.xml`,
   `values-vi/strings.xml`, `FeatureDrawer.kt`, `crates/ofa/src/i18n/vi/*.tsv`, `docs/cli.md`,
   `docs/remote.md`, `skills/ofa-browser/SKILL.md`, `AGENTS.md`, `control/protocol.rs` (`Request`),
   `control/server.rs` (`serve` match), root `error.rs`, `cli/control.rs`, the `dispatch` match in
   `control/client.rs`, `control/client/help.rs`, the root arm list in `control/remote_class.rs`,
   `remote/confirmed.rs` (`ConfirmedAction`), `settings_window/pages/remote.rs`, and the `mod` lines in `remote.rs`,
   `remote/tests.rs` (no keep-sorted markers), `cli/tests.rs`, `control/remote_class.rs` and
   `main.rs`.
   - Every phase starts with a **scaffold task `S0`** (Haiku low, no review). It creates the
     phase's new empty modules and test files and adds all their `mod` lines in one go. After
     that, the parallel tasks never edit a `mod` list.
   - One merge at a time (dispatch rule). In one working tree, two tasks that edit the same file
     run one after the other.

## Phases

Severity: **serious** = auth, permissions, data on disk, secrets, network, IPC, destructive paths,
or boot (feature-workflow step 3). Worker/reviewer per the routing table: serious = Opus high /
Opus high + advisor; new multi-file logic = Opus medium / Opus high; pattern code, UI, tests, docs
= Sonnet medium / Opus medium; lookups = Haiku low.

Done commands: a cargo filter that matches no test exits 0, so every task **creates** the named test
file, and the filter targets that module. Rust: `cargo test -p ofa --locked <module path>`; several filters go after `--`. Android:
`cd android && ./gradlew testDebugUnitTest --tests io.github.thangvofastboy.ofa.remote.<Class>`.
Full gates (`just ci`, `just lint-linux`, `just lint-windows`, gradle `testDebugUnitTest`) run once
at the dispatch's final step, not per task (user rule).

| Phase | Goal | Depends on | Mergeable unit | Blocked by |
|---|---|---|---|---|
| P0 | Make room: router table with pre-login policy, split `devloop.rs`, `pump.rs`, room in `error.rs` (no behaviour change) | – | 1 PR | – |
| P1 | Peer server side: loopback Host check, consented loopback listener, loopback buckets, `kind`/`origin`/`approved`, `ofa remote pair-code` over SSH, AGENTS.md E2 | P0 | 1 PR | – |
| P2 | Peer client: token store, SSH link and pairing, Remote PC rows (no PWA tab), `ofa remote peers`, in-memory peer secret | P1 | 1 PR | – |
| P3 | CLI relay `/api/control`, classification, remote-confirm tickets and in-process confirmed jobs, `ofa remote peer run`, AGENTS.md E1 | P2 | 1 PR | – |
| P4.A-K | Feature groups (Rust classification/typed calls/confirmed entries + Android screen) | P3 | 1 PR per group | – |
| P5 | PC GUI for a peer | P2, P3 | 1 PR per panel | – (Q7 default) |
| H0 | Headless spike | – | **done 2026-12-28: go** (not merged; `2026-12-28-h0-results.md`) | – |
| H1-H6 | Run at boot before login | H0; H2 also P0 (not P3) | 1 PR (H1-H3), 1 PR (H4-H6) | – (Q12 default) |
| H7 | Cold-boot QA with linger | H6 | manual | – |

H1, H3, H4 and H5 touch different files from P0-P2 (`cli.rs`, `app.rs`, `window_mode.rs`,
packaging), so they may run alongside them. H2 edits `remote/api.rs` and route files, so it runs
after P0 and never at the same time as a P1 task that edits `remote/api.rs`. Row 9 does not wait for row 8: H2 refuses at today's routes that open
a PC dialog, and P3.T2b adds the relay's `ComputerConfirm` refusal (whichever lands second wires the
other).

### P0 Make room

| id | files | work | done command | severity | worker / reviewer |
|---|---|---|---|---|---|
| P0.T1 Base: 937d577417e66a840c48cd89144ffa11bb7d4e75 | `remote/api.rs`, `remote/api/router.rs` (new), `remote/api/host.rs` (new), `remote/api/route_spec.rs` (new: `RouteSpec { path, method, pre_login: PreLogin, approval: Approval }`), each group module (`remote/tasks.rs`, `remote/devloop.rs`, `remote/peek.rs`, `remote/api/claude_commands.rs`, `remote/api/cleanup_routes.rs`) gains a `pub(super) const ROUTES: &[RouteSpec]`, `remote/tests/router_policy.rs` (new) + its `mod` line | Move `authorized`'s path match and the 405 tables into a route table in `router.rs`. Review round 2 A: **every route, including each group's routes, declares two columns.** `PreLogin::{Refuse, Allow, AllowSshCode}` defaults to `Refuse`. `Approval::{Any, ApprovedOnly}` is `ApprovedOnly` for every non-GET unless the route is listed `Any`. The `Any` non-GET list is explicit and reviewed, and equals `REVIEWED_ANY` in `remote/tests/router_policy.rs` exactly: `/api/agents/favorite`, `/api/command`, `/api/pair`, `/api/stop`, `/api/tabs/rename`, `/api/terminal/click`, `/api/terminal/file`, `/api/terminal/focus`, `/api/terminal/image`, `/api/terminal/input`, `/api/terminal/scroll`, `/api/terminal/scrollback`, `/api/unpair`, `/api/usage/refresh`. Decision (round 3 note): `/api/stop` only stops autopilot, which lowers activity, so it is `Any` and pre-login `Allow`. Decision (P0 review): `/api/pair` is `Any` because it is answered before authentication, when no device exists to be approved; its `AllowSshCode` column is what limits it. Decision (P0 review): POST `/api/tasks` (start a task) is pre-login `Refuse`, because starting one opens the `ofa task start` limits confirmation, which only the logged-in user can answer, so it waits for login. Decision (P0 review): the prompt answer (POST `/api/agents/{pane}/prompt`) is `ApprovedOnly` while terminal input is `Any`: it answers an agent's permission or plan prompt, which grants the agent new rights, whereas typed input is only what the phone shows on screen; it stays pre-login `Allow` so an approved phone can unblock an agent before login. Exception routes, approval-flag routes (`/api/decide`, `/api/pr/merge`, `/api/profile`, `/api/cleanup*`, task act verbs, claude command send, tab/agent close) stay `ApprovedOnly`. Group fallbacks (`claude_commands`, `tasks`, `devloop`, `peek`) stay an unsorted list in today's order, without keep-sorted markers. **The router dispatches from the specs** (round 3 item 5). A group's path asked with a method that has no row (`Lookup::GroupMethod`) is still answered by the group, so its gate-then-405 order is kept, and it carries `RouteSpec::strictest` (`ApprovedOnly`, `Refuse`) for column enforcement: it looks up the `RouteSpec` (router table or the group's `ROUTES`) before calling any handler, and a path with no spec answers 404, so a route missing from `ROUTES` fails closed. Move `host_allowed`/`permitted` into `host.rs`. Auth order is unchanged. `LoginState` is always `LoggedIn` and every device counts as approved until H2 and P1.T4, so behaviour does not change. Test: iterate the router table **and every group's `ROUTES`**, assert both columns are set on every route, assert every non-GET `Any` route is in the reviewed list, assert that a path a group's handler would accept but its `ROUTES` lacks answers 404 (one probe per group), and assert every Android/PWA route literal is covered (compared against the tables, no hard-coded count). `/api/control` is one row here; it enforces both columns per class inside `control_relay` (P3.T2b). | `cargo test -p ofa --locked -- remote::tests::router_policy remote::tests::api remote::tests::failure_paths` | serious (auth path, many callers) | Opus high / Opus high + advisor |
| P0.T2 Base: 937d577417e66a840c48cd89144ffa11bb7d4e75 | `remote/devloop.rs`, `remote/devloop/app.rs` (new) | Move the `/api/app/*`, bell, caffeine, clipboard and theme handlers to `devloop/app.rs`. The `devloop::route` signature stays the same. | `cargo test -p ofa --locked -- remote::tests::devloop remote::tests::pc_control remote::tests::theme` | normal | Sonnet medium / Opus medium |
| P0.T3 Base: 937d577417e66a840c48cd89144ffa11bb7d4e75 | `remote/pump.rs`, `remote/pump/jobs.rs` (new) | Move the bodies of the `impl Backend for AppBackend` methods into `pump/jobs.rs`, leaving one-line delegations. New groups take one `Backend` method with a `Call` enum, like `tasks(call)`. Remote-confirmed actions (P3.T6) will run here, through `ops::run`. | `cargo test -p ofa --locked remote::tests::pump_jobs` | normal | Sonnet medium / Opus medium |
| P0.T4 Base: 937d577417e66a840c48cd89144ffa11bb7d4e75 | `error.rs` (992 lines), `error/` (new submodules if needed) | Make room in the root `Error` (review #11). Move non-enum code (helpers, `From` glue, diagnostics) out to `error/`. Set the rule for this plan: peer, relay, ticket and pair-code errors nest under `remote::Error` (`remote.rs:85`), and headless, boot-wait, window-mode and autostart errors go under one new root variant `Startup(#[from] startup::Error)`, added in H1. After this task `error.rs` is at most about 960 lines. | `cargo test -p ofa --locked error` and `wc -l crates/ofa/src/error.rs` ≤ 960 | normal | Sonnet medium / Opus medium |

Parallel: **T1 ∥ T2 ∥ T3 ∥ T4** (disjoint files; T1 keeps the `devloop::route` call unchanged).

### P1 Peer server side (on the PC being controlled)

| id | files | work | done command | severity | worker / reviewer |
|---|---|---|---|---|---|
| P1.S0 Base: 9a5b187fc0776993480ea7a501402ca6a401d7f1 | `remote.rs` (`mod peer_consent;`), `control/server.rs` (`mod pair_origin;`), `remote/tests.rs`, `cli/tests.rs`, `i18n.rs` (`include_str!("i18n/vi/peer.tsv")`), new empty `i18n/vi/peer.tsv`, `remote/peer_consent.rs`, `control/server/pair_origin.rs`, `remote/tests/{host_forward,loopback_listener,loopback_bucket,device_kind,peer_consent}.rs`, `cli/tests/pair_code.rs` | scaffold: every `mod` line and empty file of P1 (review round 2 G) | `cargo test -p ofa --locked --no-run` | normal | Haiku low / none |
| P1.T1 Base: 9a5b187fc0776993480ea7a501402ca6a401d7f1 | `remote/api/host.rs`, `remote/tests/host_forward.rs` | Accept a loopback IP literal (`127.0.0.1`, `[::1]`) on any port. Names other than `localhost` and the allowed hosts keep the port rule. DNS-rebinding tests: `localhost:other`, `evil:port` and a LAN IP on another port are refused. | `cargo test -p ofa --locked remote::tests::host_forward` | serious | Opus high / Opus high + advisor |
| P1.T2 Base: 9a5b187fc0776993480ea7a501402ca6a401d7f1 | `remote/config.rs` (`peer_link`, `peer_port` keys), `remote/peer_consent.rs`, `remote/pump.rs` (`start`), `remote/http.rs` (`Request` gains `listener: Listener { Main, Peer }`), `remote/watchdog.rs`, `settings_window/pages/remote.rs`, i18n `settings.tsv`, `remote/tests/{loopback_listener,peer_consent}.rs` | `peer_link` follows the auto clean up consent pattern (`settings_window/pages/cleanup.rs` and its state file): it is on only when the config key is set **and** the state file holds the confirmation from the Settings dialog; any turn-off clears the confirmation. While on, the app serves a **dedicated peer listener** on `127.0.0.1:peer_port` (default `port.checked_add(1)`; at port 65535 the user must set `peer_port`, and `peer_link` refuses to turn on without one), tagged `Listener::Peer`, with its own `Peers` (T3), whatever `bind` is. The main listener is always `Listener::Main`, even when `bind` is loopback, so existing phones keep working unchanged (review round 2 F). The watchdog probes both. Tests: a config edit without the confirmation opens nothing; turning it off clears the confirmation; a loopback main bind is still `Main`. | `cargo test -p ofa --locked -- remote::tests::loopback_listener remote::tests::peer_consent` | serious (network, consent) | Opus high / Opus high + advisor |
| P1.T3 Base: 9a5b187fc0776993480ea7a501402ca6a401d7f1 | `remote/lockout.rs`, `remote/http.rs` (`serve` takes its `Peers` from the caller), `remote/api.rs` (lockout call sites in `authenticate` and `pair`), `remote/tests/loopback_bucket.rs` | The per-address slot is taken at `accept` (`http.rs:580-582`), so each listener gets its own `Peers` instead of a per-device cap. Loopback bearer failures count apart from loopback pairing failures, and `/api/pair` from loopback keeps the strict lockout. A local process can still use up the 24 loopback slots; this is documented. | `cargo test -p ofa --locked remote::tests::loopback_bucket` | serious | Opus high / Opus high + advisor |
| P1.T4 Base: 9a5b187fc0776993480ea7a501402ca6a401d7f1 | `remote/devices.rs` (`kind`, `origin`, `approved`; a second file `remote-devices-ext.json`), `remote/api.rs` (`pair`: `kind` only from `Listener::Peer` or an SSH-issued code, never from the body), `remote/api/router.rs` (applies `Approval`; a peer token works only on `Listener::Peer`; any non-GET from a peer needs `terminal_secret.is_set()` **and** a matching secret header; `secret_gate` alone is not enough, because it passes with no secret on a tailnet or loopback bind; review round 2 H, round 3 item 3), `settings_window/pages/remote.rs` (peers listed apart; Approve button, which works only after login), `control/client/local/remote.rs` (`remote status` shows kind and approval), i18n `settings.tsv`, `remote/tests/device_kind.rs`, `cli/tests/remote_commands.rs` | Review #9, #4, round 2 D/F/H. `Kind { Phone, Peer }`: `Peer` only when paired through `Listener::Peer` or with an SSH-issued code. `Origin { Screen, Ssh }`. **Unapproved devices, and every SSH-origin or peer device, live in `remote-devices-ext.json`.** Old builds never read that file, so a downgrade drops them (fail closed). `remote-devices.json` keeps only screen-paired phones, in today's format. Approval is the security boundary: an unapproved device gets the `Approval::Any` routes only, with no `RemoteConfirm` and no exception routes. `MAX_DEVICES` (8) counts devices across both files (round 3 note). `remote status --json` also reports `peer_port` (used by P2.T2). Tests: downgrade simulation (an old-format reader sees no ext devices); the device cap spans both files; a peer non-GET with the secret unset on a tailnet bind → 403 `secret_required`; kind cannot be set from the body; a peer token on `Main` → 401; a peer non-GET with a wrong secret → 403; an unapproved device on an `ApprovedOnly` route → 403 `needs_approval`. An unapproved device asking a group path with a method it has no row for (`Lookup::GroupMethod`, strictest spec) → 403 `needs_approval`, never the other method's `Any` row. | `cargo test -p ofa --locked -- remote::tests::device_kind cli::tests::remote_commands` | serious (disk format, permissions) | Opus high / Opus high + advisor |
| P1.T5 Base: 9a5b187fc0776993480ea7a501402ca6a401d7f1 | `control/socket.rs` (capture the peer PID with `SO_PEERCRED` **at accept** and carry it in `Incoming`), `control/protocol/settings.rs` and `control/server/settings.rs` (a `PairCode` call), `control/server/pair_origin.rs`, `cli/control/remote.rs` (`ofa remote pair-code`), `remote/devices.rs` (a second pairing slot for SSH codes), `cli/tests/pair_code.rs` | Q9 decided; review #2, round 2 E. Linux only; other OSes refuse. **`approved` is the boundary; the ancestry check is defence in depth.** `ssh localhost ofa remote pair-code` from a pane passes it, which is why SSH pairings start unapproved. The `/proc` walk runs off the UI thread (the socket worker or the background executor), using `sysinfo`. The chain must include an `sshd` or `sshd-session` process owned by uid 0, and must include neither the Herdr server nor this app. Refused under `Via::Mcp`. The code appears only in the CLI's answer: the response type has a redacting `Debug`, and the code is never logged or written. Five tries per code. A toast and a history entry record the issue. Tests: a pane ancestry is refused; a missing root `sshd` is refused; `sshd-session` is accepted; MCP is refused; `Debug` shows no digits; an on-screen pairing survives; the ancestry check is fed by an injected process table (no real `/proc`). | `cargo test -p ofa --locked cli::tests::pair_code` | serious (pairing) | Opus high / Opus high + advisor |
| P1.T6 Base: 9a5b187fc0776993480ea7a501402ca6a401d7f1 | `AGENTS.md` (line E2), `docs/cli.md` (`ofa remote pair-code`, `remote status` kind and approval), `docs/remote.md` | Review #16: E2 and the CLI docs land in the same PR as the code they cover. | `git diff --check` and `just check-sorted` | normal (docs) | Sonnet medium / Opus medium |

Order: S0 → (**T1 ∥ T2**) → **T3** (after T2: both change how `serve` gets its `Peers`) → **T4**
(after T3: both edit `remote/api.rs`; after T2: both edit `settings_window/pages/remote.rs`) →
**T5** (after T4: both edit `remote/devices.rs`) → **T6**. H1 also edits `remote/pump.rs`, so H1 runs after P1.T2, never beside it. T1 is the only task that runs beside T2.
That is the single ordering statement for P1 (review #15).

### P2 Peer client (on the controlling PC)

| id | files | work | done command | severity | worker / reviewer |
|---|---|---|---|---|---|
| P2.S0 Base: 4e4e1d8897fcd3cd138b740b55b05755fb47994d | `remote.rs` (`mod peer;`), the `remote/peer/` module tree (`store`, `link`, `secret`, `error`) and its `tests` dir, `menu.rs` (`mod peer_secret;`), `cli/tests.rs`, `menu/devices/host_menu/tests.rs` | scaffold, including the `mod peer_secret` and `mod secret` lines (review round 2 G) | `cargo test -p ofa --locked --no-run` | normal | Haiku low / none |
| P2.T1 Base: 4e4e1d8897fcd3cd138b740b55b05755fb47994d, **done 2026-12-28** | `remote/peer.rs`, `remote/peer/store.rs`, `remote/peer/error.rs` (nested under `remote::Error`, not root), `remote/peer/tests/store.rs` | `peers.json` in the state dir, mode 0600, created atomically: name, SSH host id, the peer's `peer_port`, token. Never in config. A file that is not 0600 or not owned by the user is refused. Typed `thiserror` errors. | `cargo test -p ofa --locked remote::peer::tests::store` | serious (secret on disk) | Opus high / Opus high + advisor |
| P2.T2 Base: 4e4e1d8897fcd3cd138b740b55b05755fb47994d, **done 2026-12-28** (Ed25519 key read over SSH, `POST /api/peer/hello` proof before every request; TCP loopback local end) | `remote/peer/link.rs`, `port_forward.rs` (reuse; add only an owner tag if needed), `remote/peer/tests/link.rs` | Learn the peer's `peer_port` over SSH by running `ofa remote status --json` on the peer (bounded output and timeout), store it in `peers.json`, and forward to the peer's `127.0.0.1:peer_port`, never to its main `port` (round 3 item 1). If the status shows `peer_link` off, say so and stop. Prefer a Unix-socket local end (`ssh -L /run/user/UID/ofa-peer-NAME.sock:127.0.0.1:port`, 0600) when the `ureq` connector allows it; otherwise use a TCP loopback with a fixed port per peer (review #18). Off-thread `ureq` client with a bearer token, bounded bodies and timeouts. Pair with the code shown on the peer, or fetched by `ofa remote pair-code` over the same SSH host. **Authenticate the server (P1 review, high 1):** another local process can squat `127.0.0.1:port+1` when the peer listener fails to bind, so at pairing the peer returns a server key or fingerprint that the controlling PC pins in `peers.json` and checks on every connect; a mismatch or a missing key gets nothing (no token sent, no request made). Mock peer server tests: pair, 401, 429 lockout, forward gone, peer token refused on a non-loopback listener, a squatter without the pinned key refused. | `cargo test -p ofa --locked remote::peer::tests::link` | serious (network, IPC) | Opus high / Opus high + advisor |
| P2.T3 Base: 4e4e1d8897fcd3cd138b740b55b05755fb47994d, **done 2026-12-28** (Remote PC page in `host_menu/peer.rs`; strings in `peer.tsv`) | `menu/devices/host_menu/peer.rs` (new), `menu/devices/host_menu.rs`, `menu/devices/host_menu/tests/peer.rs` (new), i18n `menu.tsv` | "Remote PC" row on an SSH device: pair (code entry, or "get a code over SSH"), status, approval state, forget. **No PWA tab** (review #18: the PWA would keep its token under a reused `127.0.0.1:LPORT` origin); the GUI is P5. | `cargo test -p ofa --locked menu::devices::host_menu::tests::peer` | normal (UI) | Sonnet medium / Opus medium |
| P2.T4 Base: 4e4e1d8897fcd3cd138b740b55b05755fb47994d, **done 2026-12-28** | `cli/control/remote.rs`, `control/client/local/remote.rs`, `cli/tests/peer_commands.rs` (new), `docs/cli.md`, `skills/ofa-browser/SKILL.md` | `ofa remote peers [--json]`: name, SSH host and paired date, read from `peers.json` through `remote::peer::store`. Never prints the token. It stays in the `remote` family, so no new `ControlCommand` variant (review low). | `cargo test -p ofa --locked cli::tests::peer_commands` | normal | Sonnet medium / Opus medium |
| P2.T5 Base: 4e4e1d8897fcd3cd138b740b55b05755fb47994d, **done 2026-12-28** (the secret is typed in the Remote PC page field once paired; no separate `menu/peer_secret.rs`) | `remote/peer/secret.rs`, `menu/peer_secret.rs`, i18n `peer.tsv` (not `menu.tsv`, which T3 edits; review round 2 G), `remote/peer/tests/secret.rs` | Q10, review #14: the peer's terminal secret is asked in a GUI prompt on the controlling PC, kept in memory per peer for the session, sent as the secret header, and dropped on forget, quit or 3 failures. Never written to disk or printed. | `cargo test -p ofa --locked remote::peer::tests::secret` | serious (secret) | Opus high / Opus high + advisor |

Order: S0 → **T1 → T2** → (**T3 ∥ T4 ∥ T5**). T3 touches `menu/devices/` and i18n; T4 touches
`cli/`, `control/client/` and docs; T5 touches `remote/peer/secret.rs` and `menu/peer_secret.rs`.

### P3 CLI relay: `/api/control`

Depends on **P2** (review #7): P3.T3 uses the peer link.

| id | files | work | done command | severity | worker / reviewer |
|---|---|---|---|---|---|
| P3.S0 (**partly done 2026-12-29**: only `control/remote_class` is scaffolded, in one file rather than one per family; the other `mod` lines come with the tasks that fill them) | `control.rs` (`mod remote_class;`), `control/remote_class.rs` with every root arm, `control/remote_class/<family>.rs` (arms return `Refused(NotClassified)` until filled; the `autostart` arm is added by whichever of P3.S0 and H5 lands second), `control/remote_class/tests.rs`, `remote.rs` (`mod control_relay; mod confirmed; mod confirm_ticket; mod remote_confirm_consent;`), `menu.rs` (`mod peer_confirm;`), `control/client/tests.rs` (`mod context_env;`), `remote/tests.rs`, `cli/tests.rs` | scaffold | `cargo test -p ofa --locked --no-run` | normal | Haiku low / none |
| P3.T1 (**done 2026-12-29**, base `b21dcc06`; compiled only under `cfg(test)` until P3.T2b calls it; `autostart enable|disable`, `config set|unset` and every Discord change but status are `Refused(Credentials)`; `review open` and `search` are `Refused(NeedsRepo)` because they have no `--repo`; `docs` paths must be relative and stay inside; `pr merge`, `ports forward`, `teleport` and `integrations install-skill` are `ComputerConfirm`; no advisor pass, none available in this session) | `control/remote_class.rs`, `control/remote_class/<family>.rs`, `control/remote_class/tests.rs` | An exhaustive `match` over `ControlCommand` and its sub-enums gives `Class { Read, Act, Terminal, RemoteConfirm(ConfirmedAction), ComputerConfirm, Refused(Reason) }`. `Run { name }` uses `desk::ALLOWED`, and a name not in it is `Refused(NotAllowed)`. The whole `remote` family (`status`, `pair-code`, `peers`, `peer run`) is `Refused` (Q8, review #10). `processes` without `--pane` is `Refused(NeedsPane)` (review round 2 C). Commands that start agents or run commands are `Terminal` (round 3 item 4): `routine run`, `fan-out`, `retry`, `gate run`, `scripts` run, `task start`; a test asserts each. Implicit-cwd commands (`search`, `docs`, `lessons`, `guard`, `review`) need `--repo` naming an open checkout, otherwise `Refused(NeedsRepo)`. `events --follow` and `wait` are refused. The other path, secret and caller-pane rules come from Approach 3. Tests: every family has a case, the `remote` family is refused, and `Run` agrees with `desk::ALLOWED`. | `cargo test -p ofa --locked control::remote_class` | serious (permissions) | Opus high / Opus high + advisor |
| P3.T2a (**done 2026-12-29**, base `04e45398`; `EnvReader` returns `OsString`, so a socket path that is not UTF-8 still errors instead of routing by pane alone; `CallerSource::Explicit` and `Context::for_relay` are `cfg(test)` until P3.T2b; a missing folder is an `io` `NotFound` saying to name `--repo`; no advisor pass, none available in this session) | `control/client.rs` (`Context` gains `caller: CallerSource { Env(EnvReader), Explicit(Caller) }` and `base_dir: Option<PathBuf>`; `caller()` and `caller_daemon()` read through it), the direct `HERDR_*` readers `control/client/local/processes.rs:140`, `control/client/browser.rs:120`, `control/client/local/review.rs:55`, the `current_dir()` users `control/client/{tabs/items.rs,work/checkpoint.rs,work/scripts.rs}` and `control/client/local/{docs,review,search,lessons,guard}.rs`, every `Context` construction site (`mcp.rs:155`, `control/client/app.rs:94`, `control/client.rs:367`), `control/client/tests/context_env.rs` (new) | Review round 2 C. Every `HERDR_*` read and every `current_dir()` default goes through `Context`. `EnvReader` is a closure injected by tests, with no `set_var` and no `set_current_dir`. The CLI and MCP keep today's behaviour (`Env` with the process env, `base_dir = current_dir`). `Context::for_relay(repo)` is `Explicit(Caller::default())` with `base_dir` set to the open checkout named by `--repo`, or `None`. Tests: a reader that returns a pane id is used, the relay context ignores it, and `base_dir` is honoured by each `current_dir()` user. | `cargo test -p ofa --locked control::client::tests::context_env` | serious (many callers) | Opus high / Opus high + advisor |
| P3.T2b (**done 2026-12-29** without tickets, base `7e54984b`: `RemoteConfirm` answers `confirm_on_computer` until P3.T6, and a body with a ticket does too; the relay is `remote/api/control_relay.rs`, a child of `api` so it reaches the backend; it runs on the connection thread, which is already off the UI thread; a relayed `--repo` must be absolute, a git checkout (`.git` present), and hold the canonical folder of a pane of this machine's own daemon (`Op::OpenFolders`); a refused command answers 403 with the reason's code, a rejected one 422 `rejected`; `Via::Remote` grants nothing, and pair-code now refuses any relayed request; the `remote_class` and `Context::for_relay` test gates are gone; no advisor pass, none available in this session) | `remote/control_relay.rs`, `remote/api/router.rs` (one row), `control/protocol/relay.rs` (`Via::Remote { device, kind }`, announce text only), `control/server/relay.rs`, `remote/tests/control_relay.rs` | Body `{"args": [...], "ticket"?: "..."}`, at most 64 words and 4 KiB; the ticket is never a CLI word. Parse → class → **per-class pre-login and approval inside the relay** (review round 2 A): `Read`/`Act`/`Terminal` = `Approval::Any`, pre-login `Allow` (only with the before-login switch); `RemoteConfirm` = `ApprovedOnly`, pre-login `Refuse`; `ComputerConfirm` = `Any`, pre-login `Refuse`. `Read`/`Act`/`Terminal` run `dispatch` on a background thread with `Context::for_relay`, output capped at 256 KiB. `RemoteConfirm` goes to P3.T6. Answers: 200; `409 confirm_required` with a ticket; 403 with a typed reason (`needs_approval`, `waiting_for_login`, ...). Clients branch on `error`. Tests: the class × approval × login-state matrix; process cwd canary; the app's own `HERDR_PANE_ID` ignored; output cap; `wait` refused. | `cargo test -p ofa --locked remote::tests::control_relay` | serious (IPC, permissions) | Opus high / Opus high + advisor |
| P3.T6 (**T6c done 2026-12-29**: Android `ControlRelay` reads `confirm_required` (ticket checked, text bounded and without controls), `ticket_expired`/`ticket_mismatch`, `target_changed` and `202 started`, and sends the ticket back; no phone screen sends words yet. **T6b done 2026-12-29**: `menu/peer_confirm.rs`, opened by `control/server/settings/peer_run.rs` on a `confirm_required` answer in the front window, click-only Yes, resend through `remote::peer::run::send` with the ticket, outcome as a flash, the command line told it waits there (428 `confirm: in_window`, exit 0); no headless GUI test, as the open-link dialog it copies has none. **T6a done 2026-12-29**, base `5148109c`: tickets, the `allow_remote_confirm` consent (`remote/remote_confirm_consent.rs`, `remote-confirm.json`), the Settings switch (`settings_window/pages/remote_confirm.rs`), and `remote/confirmed.rs` serving **Quit and Detach**; the handler is `remote/api/remote_confirm.rs`, answering `428 confirm_required` with ticket, host and text, `202 {started, ran}`, `409 target_changed|ticket_expired|ticket_mismatch` with `ran:false`; the socket test is `control/server/tests/no_confirmed_field.rs`, which found that serde's internal tag drops unknown fields on a unit op, so it asserts such a field is refused or carries nothing; E1 is in AGENTS.md with a closing sentence saying only quit and detach are served so far. **Left for T6b+:** PrQueue and RestoreCheckpoint targets and the other E1 actions, `menu/peer_confirm.rs` for `ofa remote peer run`, Android `ControlRelay` mapping of the new codes and its confirm sheet, outcome in the remote history and event stream (today a flash on the detached window and a log line), and the `LoginState` invalidation test; no advisor pass, none available in this session) | `remote/confirm_ticket.rs`, `remote/confirmed.rs` (`ConfirmedAction` and its resolver), `remote/pump/jobs.rs` (verify job), `remote/remote_confirm_consent.rs`, `remote/config.rs` (`allow_remote_confirm`), `settings_window/pages/remote.rs`, i18n `peer.tsv`, `remote/tests/confirm_ticket.rs`, `control/protocol/tests/no_confirmed_field.rs` (new) | Confirmed entries are in-process remote jobs, never a socket `Request` variant or field. `allow_remote_confirm` uses the consent pattern and is refused while `terminal_secret` is not set. **Ticket:** binds device id, the canonical parsed command, and the resolved target (worktree id and HEAD; PID plus start time; branch and SHA; k8s/Argo resource and generation). Expiry is checked on **both** `Instant` and wall clock (unix seconds), so a suspend does not stretch it (review low). At most 4 open tickets per device; invalidated on unpair and flag-off. **Redeem** (review round 2 B): consume atomically, run every gate again, `secret_gate` must pass again; then a UI-thread job **only re-resolves and verifies the target**. The action itself runs on the background executor and acts **only on the verified snapshot** (round 3 item 2): a push uses the explicit `<sha>:refs/heads/<branch>`, with `--force-with-lease=<branch>:<expected sha>` where it applies; a kill uses a pidfd opened during verification; k8s/Argo changes carry a `resourceVersion` precondition; a worktree removal re-checks HEAD and cleanliness under a per-target lock. Actions are serialized per target (a lock keyed by the resolved target). Each `remote/confirmed/<group>.rs` follows this contract and tests it in its `confirmed_<group>` file. The answer is `202 {"started": id}`; the outcome goes to the remote history and to the event stream (`/api/stream` notice, `ofa events`). If verification fails, the ticket is spent, nothing ran, and the answer says so: `409 {"error":"target_changed","ran":false}`, so the caller asks for a new ticket. Tests: replay; two redeems for the same target run one after the other; another device; expiry by `Instant` and by wall clock; target changed → `ran:false`; same ticket with different args refused (review low); flag off → `ComputerConfirm`; config edit without consent; secret unset; wrong secret at redeem; double redeem runs once; serde rejects any `ticket`/`confirmed` field on the socket, from MCP or with a forged `Via::Remote`. The `LoginState` invalidation test (`remote/tests/confirm_ticket_login.rs`) is added by **whichever of P3.T6 and H2 lands second** (review round 2 G). | `cargo test -p ofa --locked -- remote::tests::confirm_ticket control::protocol::tests::no_confirmed_field` | serious (bypasses the computer dialog) | Opus high / Opus high + advisor |
| P3.T3 (**done 2026-12-29** without the confirm dialog, base `af94f54f`: `menu/peer_confirm.rs` waits for tickets in P3.T6, since the peer answers `confirm_on_computer` until then; the call is `SettingsOp::PeerRun`, served in `control/server/settings/peer_run.rs`, which loads the peer and runs it on the background executor and copies the peer's terminal secret from `Secrets`, counting a refusal; a relayed (`Via::Remote`) call is refused so a device never reaches a third computer; `Args` keeps what follows the first `--` apart from flags, help and positionals, and `finish` still refuses a stray `--`; the link's `Client::control` returns 2xx and reasoned refusals as answers and the link's own stops (401, approval, secret, lockout) as errors; the answer is capped at 200 KiB under the socket's 256 KiB; tests are `cli::tests::peer_run`, `remote::peer::tests::run`, a link test and `control::client::tests::peer_answer`; no advisor pass, none available in this session) | `remote/peer/run.rs`, `cli/control/remote.rs` (`ofa remote peer run NAME -- WORDS`), `control/protocol/settings.rs` and `control/server/settings.rs` (a `PeerRun` call, so the controlling app, which holds the token, does the sending), `menu/peer_confirm.rs` (GUI dialog), i18n `peer.tsv`, `cli/tests/peer_run.rs` | Sends the words through the peer link and prints the answer. On `confirm_required`, the controlling app shows `menu/peer_confirm.rs`. The dialog shows the peer host and the action text, bounded to 512 chars, with control characters replaced. Confirming resends with the ticket. On `ticket_expired` or `target_changed`, it asks for a new ticket and shows the new text again. A `202 started` answer is followed by the outcome from the event stream. An `ofa` flag never confirms. | `cargo test -p ofa --locked cli::tests::peer_run` | serious | Opus high / Opus high + advisor |
| P3.T5 (**done 2026-12-29** for the codes that exist, base `1d11b11f`: `ControlRelay.kt` maps today's refusals to `Relayed`; `confirm_required`, `ticket_expired`, `target_changed` and `202 started` land with P3.T6, and no screen sends words yet; `Api.control` is the one call; `ControlRelayTest` 2 tests passed) | `android/.../remote/ControlRelay.kt` (new), `android/.../remote/Api.kt` (one call), `android/app/src/test/.../remote/ControlRelayTest.kt` (new) | Phone client: send words, parse the `--json` answer, and map `error` codes (`use_typed_route`, `confirm_on_computer`, `confirm_required`, `ticket_expired`, `target_changed`, `needs_approval`, `waiting_for_login`, `refused`; and `202 started`, followed by the outcome) to typed results. On `confirm_required`, show the phone's confirm with host and exact text and resend with the ticket. On `ticket_expired`, re-request and show the text again. | `cd android && ./gradlew testDebugUnitTest --tests io.github.thangvofastboy.ofa.remote.ControlRelayTest` | normal | Sonnet medium / Opus medium |
| P3.T4 (**partly done 2026-12-29**, base `7d7791be`: the `docs/remote.md` drift (phones do send text to agents, behind the terminal gate) is fixed, `ofa remote peer run` is in `docs/remote.md`, `docs/cli.md` and the skill's table and description; **E1 and the 2026-12-22 line wait for P3.T6**, since E1 lands with the remote confirms it covers, and the ticket part of the relay section with them) | `AGENTS.md` (line E1, plus the amendment of the 2026-12-22 task-worktree line, review #12), `docs/remote.md`, `docs/cli.md`, `skills/ofa-browser/SKILL.md` | E1 lands with the code it covers. Also the `docs/remote.md` relay and ticket section, the drift fix, and the `ofa remote peer run` docs. | `git diff --check` and `just check-sorted` | normal (docs) | Sonnet medium / Opus medium |

Order: S0 → (**T1 ∥ T2a ∥ T6**) → T2b → T3; **T4 ∥ T3**; **T5 ∥ T1..T4** (Android only). T1, T2a and T6 are
disjoint (`control/remote_class/`, `control/client*` + `mcp.rs`, `remote/`). T6 edits `settings_window/pages/remote.rs`,
which nothing else in P3 touches.

### P4 Feature groups

Each group is one PR, with three tasks:
- **Rust** (`.R`): classification entries in the family's `control/remote_class/<family>.rs`, plus a
  new CLI command where none exists. Each new call gets `control/protocol`, `control/server`,
  `cli/control` parsing, `--help` and its tests.
- **Android** (`.K`): a screen that calls `/api/control` through `ControlRelay.kt` (P3.T5), or a
  typed route. It is unit-tested on JSON fixtures, so it never needs the Rust side running. Before
  `.R` and `.K` start, the `S0` step writes each command's `--json` response shape into this plan
  under the group id, and `.K` uses those shapes as its fixtures.
- **Docs and strings** (`.Z`): `docs/cli.md`, `strings.xml` and `values-vi`, `FeatureDrawer.kt`,
  i18n tsv. Run serially, last in the group.

Each group starts with an `S0` scaffold task (Haiku low). **Only `S0` edits the shared CLI files**
(review #13): new `ControlCommand` variants and their parse arm in `cli/control.rs`, the `dispatch`
arm in `control/client.rs`, the help entry in `control/client/help.rs`, the `mod` lines in
`cli/tests.rs` and `main.rs`, the root arm in `control/remote_class.rs`, and any root `error.rs`
variant. New arms return a typed `Unsupported` until `.R` fills them in. `S0` tasks of different
groups run one after the other. Then `.R ∥ .K` inside the group (disjoint files). Across groups, `.R` tasks run in parallel when their
family files differ. **At most one `.K` task runs at a time** (shared Android files).
- **RC rows** get a `ConfirmedAction` variant and resolver in `remote/confirmed/<group>.rs`. S0
  creates the file and adds the variant. It runs as an in-process job (P3.T6), never as a socket
  `Request`. Each RC row adds a test in `remote/tests/confirmed_<group>.rs` showing that the socket,
  MCP and a forged `Via::Remote` cannot reach it (review #1). The phone's confirm screen shows the
  host and the exact action.
- **The other D/O rows** open the PC's dialog.

| id | rows | Rust files (.R) | Android files (.K) | done commands | severity | worker / reviewer |
|---|---|---|---|---|---|---|
| P4.A (**done 2026-12-29** in Rust & Android: `POST /api/panes/rename` and `/api/workspaces/rename` through one `tab_rename::Renamed` route and `Op::Rename`; phone renames a workspace by holding its card header and renames a pane from the agent row menu (`WorkspaceTools.kt` + `Api.renamePane`). `ofa window close [ID]` and `ofa workspace close ID` added as `RemoteConfirm` targets in `remote/confirmed/worktree.rs`, refusing local CLI execution; tests in `remote/tests/confirmed_tabs.rs`. Android `PcSessionsSection` and `PcCommandRunnerSection` in `ControlCommandRunner.kt` wired into `PcControlScreen.kt` with `RemoteConfirmDialog`; tests `ControlCommandRunnerTest`, `WorkspaceToolsTest`.) | 6, 7, 8 | `control/protocol/tabs.rs`, `control/server/tabs.rs`, `cli/control/tabs.rs` (pane rename, pane move, workspace rename, window pick, as socket calls), `control/remote_class/tabs.rs`; RC (workspace/window close, detach, quit) as `ConfirmedAction` variants in `remote/confirmed/tabs.rs`, never socket calls; `cli/tests/pane_commands.rs` (new), `remote/tests/confirmed_tabs.rs` (new) | `WorkspaceActions.kt` (new), `PcControlScreen.kt`, `WorkspaceActionsTest.kt` (new) | `cargo test -p ofa --locked cli::tests::pane_commands`; `--tests ...remote.WorkspaceActionsTest` | .R serious (D: close/quit) / .K normal | .R Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.B (**done 2026-12-29** in Rust & Android: `POST /api/worktrees/new` through `HerdrWindow::new_worktree_from`; `ofa notes get\|set\|clear --workspace ID`, which a relay must use; phone New worktree and `WorktreeNotesDialog` (`WorkspaceTools.kt`) on the workspace card. `ofa worktree remove ID` and `ofa task tidy ID` added as `RemoteConfirm` targets in `remote/confirmed/worktree.rs`, verifying clean tree/`HEAD` and `(task_id, head)` pairs under locks, refusing local CLI execution; tests in `remote/tests/confirmed_worktree.rs`.) | 9, 10, 11 | `control/protocol/work.rs`, `control/server/work.rs`, `cli/control/work.rs` (worktree new/open with repo and branch, notes), `control/remote_class/work.rs`; RC (worktree remove, task tidy) in `remote/confirmed/worktree.rs`; `cli/tests/worktree_commands.rs` (new), `remote/tests/confirmed_worktree.rs` (new) | `Worktrees.kt` (new), `WorktreesTest.kt` (new) | `cargo test -p ofa --locked cli::tests::worktree_commands`; `--tests ...remote.WorktreesTest` | serious (D) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.C (**done 2026-12-29**: Rust relay classification/open-checkout/pre-login updates in `control/remote_class.rs` and `remote/api/control_relay.rs` — `orchestrator items` requires `--repo`, `timeline`/`cost`/`retry` accept optional `--repo` validated when present, `gate status --repo` validated, `ComputerConfirm` answers `waiting_for_login` before login; `remote/tests/orchestrator_relay.rs`. Android `Api.kt`/`ControlRelay.kt` now accept top-level JSON array replies from `/api/control`, and `Orchestrator.kt`/`OrchestratorModels.kt` add the Orchestrator screen for companies, budget, digest, synced board, routines, runs/gates/timeline/retry/verdict, org, personas, fan-out, and agent messages, wired into `FeatureDrawer.kt` and `Home.kt` with `strings.xml`/`values-vi` and `OrchestratorTest.kt`.) | 19, 22, 23, 25, 26 | class files `control/remote_class/{routine,company,persona,org,budget,gate,review,retry,timeline,digest,fan_out,message,orchestrator}.rs` (most run in-process through `local::*`); `remote/tests/orchestrator_relay.rs` (new) | `Orchestrator.kt` (new), `OrchestratorTest.kt` (new) | `cargo test -p ofa --locked remote::tests::orchestrator_relay`; `--tests ...remote.OrchestratorTest` | serious (starts agents; approvals) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.D (**done 2026-12-29**: `review open [--against REV \| --commit REV] --repo PATH` routed via `TabOp::Review` + `control/remote_class.rs`; `POST /api/changes/scope` for scoped diffs and `POST /api/lessons` edit/forget; `checkpoint restore ID` as a `RemoteConfirm` target in `remote/confirmed/checkpoint.rs` with checkout/branch/`HEAD` check under a per-checkout lock and `checkpoint::direct::restore` (no-id stays `ComputerConfirm`); tests `cli::tests::checkpoint_relay` and `remote::tests::confirmed_checkpoint`. Android `Checkpoints.kt` adds `RemoteConfirmDialog`, `Changes.kt` adds Uncommitted/Against/Commit scope chips, `DevLoopPanels.kt`/`DevLoopScreen.kt` wire checkpoint restore confirm and lesson edit/forget, with `CheckpointsTest.kt`.) | 29, 31, 32 | class files `control/remote_class/{review,lessons,checkpoint}.rs` (review --against, lessons edit, both with `--repo` required); RC (checkpoint restore) in `remote/confirmed/checkpoint.rs`; `cli/tests/checkpoint_relay.rs` (new), `remote/tests/confirmed_checkpoint.rs` (new) | `DevLoopPanels.kt`, `Checkpoints.kt` (new), `CheckpointsTest.kt` (new) | `cargo test -p ofa --locked cli::tests::checkpoint_relay`; `--tests ...remote.CheckpointsTest` | serious (D) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.E (**done 2026-12-29**: `ofa git commit MESSAGE` (`WorkOp::Commit`, `Class::Act`), `ofa git push`, `ofa pr create [--title T] [--body B]`, `ofa pr comment TEXT`, `ofa pr review approve\|changes\|comment [--body B]`, and `ofa pr queue` as `RemoteConfirm` targets in `remote/confirmed/git.rs` bound to verified `HEAD` SHA / PR head OID (`git::push_sha`, `git::create_pr_with_head`, `pr_actions::{comment_now,review_now,queue_now}`); tests `cli::tests::git_commands`, `remote::tests::confirmed_git`, and `no_confirmed_field`. Android `GitActions.kt` + `GitPrActionsSection` in `PullRequest.kt`, EN/VI strings, and `GitActionsTest.kt`.) | 33, 34 | commit as a socket call in `control/protocol/work.rs`, `control/server/work.rs`; RC (push, PR create, PR comment/review, queue add) in `remote/confirmed/git.rs`, never socket calls; `control/remote_class/work.rs`; `cli/tests/git_commands.rs` (new), `remote/tests/confirmed_git.rs` (new) | `GitActions.kt` (new), `PullRequest.kt`, `GitActionsTest.kt` (new) | `cargo test -p ofa --locked cli::tests::git_commands`; `--tests ...remote.GitActionsTest` | serious (O) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.F (**done 2026-12-29**: `ofa processes kill PID --pane ID` as a `RemoteConfirm` target in `remote/confirmed/process.rs` verifying PID + start time and subtree ancestry under a lock before sending `SIGTERM` — never a socket call; `ports forward` and `teleport` stay `ComputerConfirm` and wait for login; row 37 SSH device clean up stays missing per Q11b; tests `remote::tests::confirmed_process` and `remote::tests::devices_relay`. Android `Devices.kt` (`HostsAndPorts` in `FeatureDrawer.kt`) + `DevicesTest.kt` for hosts, system load, ports, teleport, pane processes with remote-confirmed kill, and local cleanup shortcut.) | 37, 40, 42, 43, 44 | `control/remote_class/{hosts,ports,processes,cleanup,teleport}.rs`; host on `/api/cleanup*` (`remote/api/cleanup_routes.rs`, `remote/cleanup.rs`) if Q11b allows; ports forward → computer dialog; RC (kill) in `remote/confirmed/process.rs` with `remote/tests/confirmed_process.rs` (new); devices overview data; teleport; `remote/tests/devices_relay.rs` (new) | `CleanupScreen.kt` (device picker), `Devices.kt` (new), `DevicesTest.kt` (new) | `cargo test -p ofa --locked remote::tests::devices_relay`; `--tests ...remote.DevicesTest` | serious (D, O, deletes on SSH) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.G (**done 2026-12-29**: strict positive allow-list `is_remote_writable_config_key` for `config set`/`unset` (appearance, `colors.*`, fonts, layout, status bar, sound, notifications) and `is_remote_readable_config_key` secret filter for `config get` in `control/remote_class.rs` — refuses `remote.*`, `updates.*`, `features.*`, integration secrets, `cleanup.*`, and unknown keys; tests `cli::tests::settings_relay` and `remote::tests::settings_relay`. Android `PcSettings.kt` (`DrawerEntry.PcSettings`) + `PcSettingsTest.kt` for themes, custom colors, fonts, safe config keys, keybinds, and integrations.) | 47, 48, 49 | `control/remote_class/{config,theme,font,keybinds,integrations}.rs` (`config set` keys allow list: no secrets, no `remote.*` keys, no `[updates]`), custom theme colours call, `cli/tests/settings_relay.rs` (new) | `PcSettings.kt` (new), `PcSettingsTest.kt` (new) | `cargo test -p ofa --locked cli::tests::settings_relay`; `--tests ...remote.PcSettingsTest` | serious (permissions) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.H (**done 2026-12-29**: `ofa k8s`, `ofa argocd`, and `ofa grafana` CLI commands reusing existing `kube`, `argocd`, and `grafana` bounded workers; `k8s scale`/`restart` and `argocd sync`/`rollback` as `RemoteConfirm` targets in `remote/confirmed/k8s.rs` verifying `metadata.generation` / app revision under `SERVICES_LOCK` — never socket calls; tests `cli::tests::services_relay` and `remote::tests::confirmed_k8s`. Android `Services.kt` (`DrawerEntry.Services`) + `ServicesTest.kt` for Kubernetes, Argo CD, Grafana, and Skills.) | 51, 52 | read-only Grafana, skills, k8s and Argo CD calls (new where missing) in `control/protocol/work.rs`, `control/server/work.rs`; RC changes (sync, rollback, scale, restart) in `remote/confirmed/k8s.rs`; `control/remote_class/work.rs`; `cli/tests/services_relay.rs` (new), `remote/tests/confirmed_k8s.rs` (new) | `Services.kt` (new), `ServicesTest.kt` (new) | `cargo test -p ofa --locked cli::tests::services_relay`; `--tests ...remote.ServicesTest` | serious (K) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.I (**done 2026-12-29**: `ofa browser screenshot TAB` (no `PATH`) returns bounded inline base64 PNG bytes (`MAX_SCREENSHOT_BYTES = 180 KiB` inside socket `MAX_MESSAGE`) as `Class::Read`, while `PATH` stays `Refused(WritesPath)`; non-macOS answers `Unsupported`; tests `cli::tests::browser_relay`, `remote::tests::browser_relay`, and `encode_screenshot` bound check. Android `BrowserRemote.kt` + `BrowserRemoteTest.kt` wired into `Browser.kt`.) | 54 | browser navigate/back/text/close; screenshot returns bounded PNG bytes instead of a PATH (`control/protocol.rs` browser calls, `control/server/browser.rs`), `control/remote_class/browser.rs`, `cli/tests/browser_relay.rs` (new) | `Browser.kt`, `BrowserRemoteTest.kt` (new) | `cargo test -p ofa --locked cli::tests::browser_relay`; `--tests ...remote.BrowserRemoteTest` | normal | Opus medium / Opus high; .K Sonnet medium / Opus medium |
| P4.J (**done 2026-12-29**: `ofa search --repo PATH` and `ofa code read FILE [--repo PATH] [--start N] [--lines N]` bounded to 400 lines / 32 KiB, canonicalized inside checkout root blocking `..`, symlink escapes, and NUL binary files; `code open`/`edit`, `scripts`, and `assist explain` verified; tests `cli::tests::code_relay` and `code_read_slices_utf8_and_blocks_escapes_and_binaries`. Android `CodeView.kt` (`DrawerEntry.CodeView`) + `CodeViewTest.kt`.) | 13, 55, 57 | code open/search (R), edit behind T, scripts run behind T, explain; `control/remote_class/work.rs`; bounded file reads within open checkouts only; `cli/tests/code_relay.rs` (new) | `CodeView.kt` (new), `CodeViewTest.kt` (new) | `cargo test -p ofa --locked cli::tests::code_relay`; `--tests ...remote.CodeViewTest` | serious (file read/write, runs commands) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |
| P4.K (**done 2026-12-29**: `update install` classified as `ComputerConfirm` (waits before login); `logs` gated behind `Class::Terminal` (secret required) with `redact_text` + 200-line / 64 KiB cap when `context.is_relayed()`, `logs --path` refused as `Credentials`, `diagnostics bundle` refused as `WritesPath`; `discord`/`db`/`assist`/`guard` verified; tests `cli::tests::app_relay` and `remote::tests::app_relay`. Android `AppRelay.kt` + `AppRelayTest.kt` wired into `PcControlScreen.kt`.) | 58, 59, 60 | updates → computer dialog; logs/diagnostics behind the secret gate, redacted and bounded; discord/db/assist/guard classes; `control/remote_class/{app,update,logs,diagnostics,discord,db,assist,guard}.rs`; `cli/tests/app_relay.rs` (new) | `PcControlScreen.kt` (updates, logs), `AppRelayTest.kt` (new) | `cargo test -p ofa --locked cli::tests::app_relay`; `--tests ...remote.AppRelayTest` | serious (O, secrets in logs) | Opus high / Opus high + advisor; .K Sonnet medium / Opus medium |

Every group also has a `.Z` task: Sonnet medium / Opus medium, done command `git diff --check` and
`just check-sorted`.

Parallel groups for `.R` in one tree. Groups that share a family file run in one lane, one after
another:
- Lane 1: A (`tabs`) → I (`browser`). I edits the shared `control/protocol.rs` (browser calls), so
  nothing else that edits that file runs while I runs.
- Lane 2: B → E → H → J (all edit `work` files).
- Lane 3: C → D. Lane 3 owns the `routine`, `company`, `persona`, `org`, `budget`, `gate`,
  `review`, `retry`, `timeline`, `digest`, `fan_out`, `message` and `orchestrator` class files.
  D's `review --against` and `lessons` go in `remote_class/review.rs` and `remote_class/lessons.rs`,
  not `work.rs` (review #13), so D follows C.
- Lane 4: F (`hosts`, `cleanup`) → G (`settings`: `config`, `theme`, `font`, `keybinds`,
  `integrations`) → K (`app`, `update`, `logs`, `diagnostics`, `discord`, `db`, `assist`, `guard`).

Class files are one per CLI family, and S0 owns the shared files, so the lanes' `.R` tasks edit
disjoint files. No more than 3 agents run at once (dispatch rule). `.K` tasks follow one at a time,
in merge order.

### P5 PC GUI for a peer (outline; detailed after Q7)

Recommended default: terminal and agents through the existing SSH device, plus `ofa remote peer run`
(P3.T3), plus native panels that read a peer source, one panel per PR.
Every P5 action that uses a phone exception or a remote confirm needs the peer device to be
approved on the target (P1.T4) and the in-memory peer secret (P2.T5). The GUI dialog on the
controlling PC names the peer host and the exact action text the target sent, bounded and printable.

| id | files | work | done command | severity | worker / reviewer |
|---|---|---|---|---|---|
| P5.T1 (**done 2026-12-29**: typed, bounded, cancellable peer client in `remote/peer/source.rs` covering health/overview/pr/tasks/cleanup/claude commands reads and confirmed writes with `X-OFA-Terminal-Secret` via `Client::send` Ed25519 nonce proof; control-char sanitization and `MAX_ITEMS`/`MAX_CONFIRM` bounds; tests in `remote/peer/tests/source.rs`.) | `remote/peer/source.rs` (new), `remote/peer/tests/source.rs` (new) | Typed, off-thread fetches of tasks, cleanup, claude commands, PR and health from the peer's JSON routes. Bounded, cancellable, never on the UI thread. | `cargo test -p ofa --locked remote::peer::tests::source` | serious (network) | Opus high / Opus high + advisor |
| P5.T2 (**done 2026-12-29**: Remote PC drawer shell in `window/peer_drawer.rs` + `window/peer_drawer/shell.rs` with peer picker, section tabs (`Status`, `Tasks`, `Clean up`, `Claude`), cancellation + generation tracking so stale reads are ignored, sanitized/bounded in-drawer `PendingConfirm` modal, `Open` button in paired peer host menu, Vietnamese translations in `i18n/vi/peer.tsv`; tests in `window/peer_drawer/tests.rs`.) | `window/peer_drawer.rs` (new), `window/peer_drawer/shell.rs` (new), `window/peer_drawer/tests.rs` (new), i18n vi | Remote PC drawer: pick a peer and a group, rendered from prepared state. | `cargo test -p ofa --locked window::peer_drawer` | normal (UI) | Sonnet medium / Opus medium |
| P5.T3 (**done 2026-12-29**: aligned `remote/peer/source.rs` tasks contract to real `/api/tasks` & `/api/tasks/{id}/{approve,cancel,retry,limits,profile}` shapes with integer IDs, `was`+`limits` payload, profile validation, and session secret header; added shared `run_peer_write` helper updating `Secrets::accepted`/`refused` with 3-refusal drop; added `window/peer_drawer/tasks.rs` + `tests/tasks.rs` and unique Vietnamese strings in `i18n/vi/peer.tsv`.) | `window/peer_drawer/tasks.rs` (new), `window/peer_drawer/tests/tasks.rs` (new), `remote/peer/source.rs` | peer tasks list and actions; cancel/retry/approve/limits/profile confirm in a GUI dialog here, then call `/api/tasks/...` | `cargo test -p ofa --locked window::peer_drawer::tests::tasks` | serious (X via typed routes) | Opus high / Opus high + advisor |
| P5.T4 (**done 2026-12-29**: aligned `remote/peer/source.rs` cleanup contract to real `PhoneView` shape with `scan: {id, window}`, `lines[]`, `size: {bytes, exact}`, `cleanup_open`, and `cleanup_remove` enforcing `1..=MAX_PHONE_IDS` ids + session secret header on GET/remove; added `window/peer_drawer/cleanup.rs` + `tests/cleanup.rs` with checkbox selection excluding computer-only & SSH-device scans and unique Vietnamese strings in `i18n/vi/peer.tsv`.) | `window/peer_drawer/cleanup.rs` (new), `window/peer_drawer/tests/cleanup.rs` (new), `remote/peer/source.rs` | peer clean up scan/ask/remove with the GUI confirm, then `/api/cleanup/remove` | `cargo test -p ofa --locked window::peer_drawer::tests::cleanup` | serious (deletes) | Opus high / Opus high + advisor |
| P5.T5 (**done 2026-12-29**: aligned `remote/peer/source.rs` Claude commands contract to real two-step flow — `fetch_agents` from `/api/agents`, `fetch_claude_commands` from `/api/claude/commands` `groups[].rows[]` with secret header, `claude_command_preview` returning 32-hex token + exact host/tab/text, `claude_command_send` taking `{"token", "confirmed"}`; added `window/peer_drawer/claude.rs` + `tests/claude.rs` and unique Vietnamese strings in `i18n/vi/peer.tsv`.) | `window/peer_drawer/claude.rs` (new), `window/peer_drawer/tests/claude.rs` (new), `remote/peer/source.rs` | claude-swap, /mods, /tutien: preview, GUI confirm, then `/api/claude/commands/send` | `cargo test -p ofa --locked window::peer_drawer::tests::claude` | serious (X) | Opus high / Opus high + advisor |
| P5.T6 (**done 2026-12-29**: split `remote/peer/source/parse.rs` from `source.rs`, aligned `PeerHealth`/`PeerOverview`/`PeerPr`/`pr_merge` to real `/api/health`, `/api/overview`, `/api/pr`, and `/api/pr/merge` shapes (`head` 40/64-hex SHA + `method`, token auth; `503` health treated as `None`), added `window/peer_drawer/status.rs` + `tests/status.rs`, removed remaining `#[allow(dead_code)]` in `peer_drawer.rs`, and added unique Vietnamese strings in `i18n/vi/peer.tsv`.) | `window/peer_drawer/status.rs` (new), `window/peer_drawer/tests/status.rs` (new), `remote/peer/source.rs`, `remote/peer/source/parse.rs` (new) | PR, checks, health, usage (read only; merge behind `allow_merge` with the GUI confirm) | `cargo test -p ofa --locked window::peer_drawer::tests::status` | normal | Sonnet medium / Opus medium |

Parallel: S0 (scaffold, Haiku low) → T1 → T2 → (**T3 ∥ T4 ∥ T5 ∥ T6**; each owns its files, i18n
lines added by S0 or serially).

### H Run at boot before login (row 9)

#### Security risks (read before H1)

1. **Exposure with nobody present.** From boot, and after logout with linger, the remote API
   answers while no one watches the screen. A lost phone or a stolen peer token can type into
   terminals (behind `allow_terminal` and the secret), start tasks and agents with the user's
   credentials, and dispatch prompts. Mitigations: only when the user turns autostart on with a
   computer dialog; the terminal secret is still required; every remote action before login goes
   to a bounded history shown at login (H2b); a notification on the phone that the PC is headless.
2. **Linger outlives logout.** The app and Herdr keep running and reachable after the user logs
   out. The Settings dialog must say so. Turning autostart off disables the unit, and it stops at the next
   logout or reboot. Stopping it now is a separate action, because after the hand-off the window is
   the service process (H5). Without linger, the end of `user@.service` at the last logout takes
   Herdr down whatever `KillMode=process` says.
3. **Phone exceptions with nobody at the computer** (automatic clean up, `confirm_on_phone`, task
   cancel/retry/approve/limits/profile restart, destructive claude-swap commands) and remote confirms (E1). Decided 2026-12-27 (Q13):
   before login all of them wait for login, except the automatic clean-up schedule.
4. **Pairing before login only over SSH** (Q9 decided). There is no screen; `ofa remote pair-code`
   over SSH still works, but only when the requester's process chain includes a root-owned `sshd`
   and not the Herdr server (P1.T5). The device starts unapproved: no remote confirm and no
   exception routes until a computer dialog after login. The code must never go to the journal or
   a file.
5. **Network.** A user unit cannot wait for `tailscaled.service` or `network-online.target`. The app
   retries its bind (`remote/boot_wait.rs`, bounded backoff). `0.0.0.0` stays refused by
   `config::permitted`. A LAN bind exposes the API to the LAN from boot.
6. **Secrets.** The keyring is locked: Linear, Grafana and DB secrets fail with a typed error, with
   no prompt and no plaintext fallback. There is no ssh-agent, so SSH devices work only with keys
   that have no passphrase. The docs must not advise removing passphrases.
7. **Encrypted homes** (ecryptfs, fscrypt, systemd-homed) are not mounted before login, so the unit
   cannot start. This is documented as unsupported.
8. **Herdr in the unit's cgroup.** With `KillMode=process`, stopping the unit leaves Herdr and every
   terminal running, which is intended. Any `MemoryMax`/`CPUQuota` on the unit would also cap
   every terminal and agent, so none is set. Terminals started before login have no
   `DISPLAY`/`WAYLAND_DISPLAY`/`DBUS_SESSION_BUS_ADDRESS` and keep that environment after login.
9. **Login hand-off input.** `app show` carries display variables from a local same-user process
   (the control socket's trust model). Values are bounded and printable, `XDG_RUNTIME_DIR` must be
   the user's own, and only a known allow list of variables is accepted.
10. **Unattended updates.** No `herdr update` before login (decided 2026-12-27): it runs at the
    login hand-off if `[updates] herdr` is on.
11. **Logs.** The headless process logs to the journal: no tokens, secrets, pairing codes or
    terminal output.
12. **Login state spoofing.** `LoginState` comes from logind, never from `app show`, so a
    same-user process cannot unlock the pre-login refusals (H2).

| id | files | work | done command | severity | worker / reviewer |
|---|---|---|---|---|---|
| H0 | **done 2026-12-28** (spike branch `spike/h0-headless`, not merged); results in `docs/plans/2026-12-28-h0-results.md` | Verdict: go. Headless `HerdrWindow` works (remote screen, typing, focus). The switch close → `request_windowing` → reopen works on Wayland and X11, and a failed switch rolls back. Three new blockers, folded into H3/H4 (see "H0 findings" below). | done | serious (gate) | Opus high / Opus high + advisor |
| H.S0 Base: 5ad5236e3dbd07e8403016e550d17fb1199a6d76 | `main.rs`/module roots, `cli/tests.rs`, `remote/tests.rs`, new empty files for H1-H5, `error.rs` (the `Startup` variant from P0.T4's rule) | scaffold; runs **after P0.T4** (review round 2 G) | `cargo test -p ofa --locked --no-run` | normal | Haiku low / none |
| H1 Base: 4e4e1d8897fcd3cd138b740b55b05755fb47994d, **done 2026-12-28** (boot_wait hooks `install` and `bring_up` through `boot_wait::failed`; an `Unattended` global skips the dependency check) | `cli.rs` (`LaunchMode::Headless`, `--headless`), `app.rs` (platform choice; no updater or dependency dialogs while headless), `remote/pump.rs` (call `boot_wait` from `start`; serial with P1.T2), `remote/boot_wait.rs`, `startup/error.rs` (new), `cli/tests/headless_launch.rs`, `remote/tests/boot_wait.rs` | Linux only; other OSes refuse at parse with a typed error before GPUI. The remote server and control socket start. `boot_wait` retries the bind with bounded backoff until the tailnet or LAN IP exists. **No `remote/watchdog.rs` change** (that file belongs to P1.T2); the watchdog keeps its current rules. | `cargo test -p ofa --locked -- cli::tests::headless_launch remote::tests::boot_wait` | serious (startup) | Opus high / Opus high + advisor |
| H2 (base `0a21061d`, **done 2026-12-29**; the refusal is a `waiting_for_login()` response, not a `Failure` variant, which other crates match exhaustively; `/api/command` waits unless the command is in `desk::BEFORE_LOGIN` (Herdr panes, tabs, workspaces), fail closed for new ones; the "allow remote control before login" switch is H5's, until then every `Allow` row answers; P3.T6 adds the ticket test; `just lint-windows` deferred to the release gates; no advisor pass, none available in this session) | `remote/headless.rs` (`LoginState` from **logind**: an active graphical session of this uid, read off-thread from `loginctl show-user`/`list-sessions` output or `/run/systemd/sessions`, polled every 5 s; never from `app show`), `remote/api/router.rs` (apply the `PreLogin` column from P0.T1), `remote/api.rs` (`Failure::WaitingForLogin`), `remote/tests/headless.rs` | Review #5 and #6. Before login the router refuses every route whose policy is not `Allow`, plus `RemoteConfirm` tickets (Q13a). `/api/pair` is `AllowSshCode` (only SSH-issued codes). Reads, terminal typing and dispatch are `Allow`. The automatic clean-up schedule is internal and keeps running. Without the autostart dialog's switch "allow remote control before login" (on by default), only `/api/health` is `Allow`. `/api/command` is `Allow` as a row but is refused per command before login: each `desk::ALLOWED` entry gains a pre-login flag, the way the relay refuses per class (P3.T2b), and a command that opens a PC popup or dialog (`new_worktree`, `worktree_notes`, `palette`, `resume_palette` and the like) answers `waiting_for_login`. Tests: iterate the router table and every group's `ROUTES` before and after login; a group path asked with a method it has no row for (`Lookup::GroupMethod`) is treated as its strictest spec and refused before login; every `desk::ALLOWED` command flagged as opening a dialog answers `waiting_for_login` before login and runs after; a forged `app show` does not flip `LoginState`. If P3.T6 has landed, H2 adds `remote/tests/confirm_ticket_login.rs` (a `LoginState` change invalidates tickets); otherwise P3.T6 adds it. | `cargo test -p ofa --locked remote::tests::headless` | serious (permissions) | Opus high / Opus high + advisor |
| H2b (base `18a9ffd0`, **done 2026-12-29**; the "View" list is the toast itself, the newest five lines and a count, with every entry written to the journal at login; the toast shows when the first window opens after login, which H3's hand-off brings; reads are not kept, only writes, pairing attempts and code issues) | `remote/prelogin_history.rs` (new), `window/flash` use at login, `remote/tests/prelogin_history.rs` (new) | Review #14, risk 1. Keep a bounded history (last 200 entries: time, device, route or command, result) of remote actions made before login. At the first login, show it in a toast plus a "View" list. Nothing secret, no terminal text. It also records each `ofa remote pair-code` issue (time, reported SSH client, never the code; P1 review nit). Headless before H2b lands, only the journal (`tracing`) records an issue. | `cargo test -p ofa --locked remote::tests::prelogin_history` | serious (audit) | Opus medium / Opus high |
| H3 (base `6ab993f2`, **done 2026-12-29** in code and headless tests; the native switch on a real Wayland and X11 desktop is not verified here, H7 covers it; `login_env` keeps its `OnceLock` and lays a session overlay over it, which the switch replaces, rather than an `RwLock`; `app show` waits up to 15 s for logind, reading it at once rather than at the next poll; a headless window that closes on its own is reopened; the retry hint is a fixed `retry_after_ms: 1000`; no advisor pass, none available in this session) | `control/protocol/app.rs` (`app show` carrying display variables only), `control/server/app.rs`, `window_mode.rs`, `window_mode/tests.rs`, `app.rs` (quit-on-last-window at `app.rs:484-491` becomes "go headless" while running under the service, and is suppressed during a switch), `login_env.rs` (the cached `OnceLock` becomes an `RwLock` so the hand-off can refresh it, review low), `window_mode/probe.rs` (new: off-thread display probe with a deadline) | Review #6 and H0. **Quit mode:** build the app with `.with_quit_mode(QuitMode::Explicit)` on the `gpui_platform::linux(...)` builder H1 adds in `app.rs`, because gpui's `QuitMode::Default` quits by itself on Linux when the last window closes, separately from `app.rs:484-491`. OFA's own quit paths must still quit: the Quit menu, closing the last window when the app was not launched headless-capable, and CLI/remote quit (`app quit`). **Probe first:** before closing any window, probe the target display off the UI thread with a deadline (5 s): connect to `$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY` and finish a `wl_display.sync` roundtrip, or open the X11 `DISPLAY` and get a reply. A compositor that accepts but never answers would otherwise block the UI thread in gpui's `WaylandConnection::attach`, which has no timeout, and the remote pump with it. On a probe failure or timeout, stay as is and report it. **Login hand-off:** when logind reports the session and `app show` arrives, the probe passes, then close the headless windows, call `request_windowing`, and reopen. `app show` carries `WAYLAND_DISPLAY`, `DISPLAY`, `XDG_RUNTIME_DIR` and `DBUS_SESSION_BUS_ADDRESS`. gpui's `GraphicalEnvironment` has no bus field, so OFA keeps the bus address itself, for notifications, the secret service and the Herdr env refresh. **Rollback:** if the switch fails, reopen headless and report it. **Logout:** display loss cannot be survived in-process (gpui's event loop returns and the process exits with status 0, with no callback). So go headless proactively when logind reports the graphical session `closing` or removed, and leave the race where the compositor dies first to H4's `Restart=always`. A normal launch that finds a headless owner sends `app show` and exits before binding the remote port. Remote calls during the switch get a retryable 503; the retry hint comes from H0's gaps (about 1 s, and 3.5-5 s for the first windowed switch of a process) until a release measurement replaces it. Under the service, Quit and a remote Quit (row 8) go headless; stopping the background service is a separate action (H5). **Tests** (`window_mode/tests.rs`): with the explicit quit mode, the last window closing during a switch does not quit; the Quit menu, `app quit`, and the last window of a non-service launch still quit; a hanging probe (a test socket that accepts and never answers) times out without closing windows; rollback; logind `closing` → headless; the env allow list (including `DBUS_SESSION_BUS_ADDRESS`) and its bounds. | `cargo test -p ofa --locked -- window_mode control::server::tests::app_show` (new `control/server/tests/app_show.rs`) | serious (IPC, startup) | Opus high / Opus high + advisor |
| H4 Base: 5ad5236e3dbd07e8403016e550d17fb1199a6d76 | `scripts/release/ofa.service` (new), `scripts/release/package-linux-distro.py`, `scripts/release/tests/test_linux_distro.py` | Ship `share/systemd/user/ofa.service`: `ExecStart=/usr/bin/ofa --headless`, `KillMode=process`, `Restart=always`, `RestartSec=5`, `[Install] WantedBy=default.target`; no `After=` on system units. `always` is required: H0 showed that display loss ends the process with **exit 0**, which `Restart=on-failure` would not restart. Shipped but not enabled; only H5's dialog enables it. The test asserts each line (review #17). | `python3 -m unittest discover -s scripts/release/tests -p test_linux_distro.py -v` | serious (boot) | Opus high / Opus high + advisor |
| H5 (base `2afed6c1`, **done 2026-12-29** in code and headless tests; native Settings rows and a real `systemctl --user` enable/boot not verified here, H7 covers them. Deviations: the section sits on the Remote control page, not General, beside the peer link; `ofa autostart` is its own family, `AppOp::Autostart`, whose status is read off the UI thread; turning remote before login off applies at once and on asks again; with the switch off only `/api/health` answers before login, pairing included; the `remote_class` arm waits for P3.S0, which has not landed; no advisor pass, none available in this session) | `autostart.rs` (new), `autostart/tests.rs`, `settings_window/pages/general.rs`, `control/protocol/app.rs` + `control/server/app.rs` + `cli/control/app.rs` (`ofa autostart status\|enable\|disable`; enable and disable open the app's dialog), `control/remote_class/app.rs` (`autostart` is `Refused` remotely; the root arm is added by whichever of H5 and P3.S0 lands second), `cli/tests/autostart_commands.rs`, `docs/cli.md`, `docs/remote.md`, `AGENTS.md` (line E3), i18n vi | Review #17. Non-deb installs get `~/.config/systemd/user/ofa.service` with `ExecStart` set to the current exe or `$APPIMAGE`, quoted for systemd. `status` warns when that path no longer exists. **Enable** runs `systemctl --user enable` without `--now` while a GUI instance runs. **Turn off** disables the unit and says it stops at the next logout or reboot, because after a hand-off the GUI *is* the service process. "Stop background service now" is a separate, explicit action that runs `systemctl --user stop ofa.service` (review low) and so closes the window. `status` reports linger (`loginctl show-user -p Linger`): without linger, the end of `user@.service` at the last logout takes Herdr down whatever `KillMode=process` says, and the dialog shows the linger command (never run as root). The dialog lists risks 1, 2, 6, 7 and 12 and has the switch "allow remote control before login" (on by default, saved in the state file). No `herdr update` while headless. | `cargo test -p ofa --locked -- autostart cli::tests::autostart_commands` | serious (boot, exposure) | Opus high / Opus high + advisor |
| H6 (base `3ab0a417`, **done 2026-12-29**; the computer adds `login: "waiting"` to `/api/overview`, which answers before login, so the badge shows before any refusal; the badge leads the header's second line; the constant and parse live in `Models.kt`, the refusal text in `Messages`; screenshot not taken, no device here) | `Api.kt` (parse `waiting_for_login`), `Home.kt` (headless badge), `strings.xml`, `values-vi/strings.xml`, `HeadlessStateTest.kt` (new) | The phone shows "PC waiting for login" and why an action was refused. | `cd android && ./gradlew testDebugUnitTest --tests io.github.thangvofastboy.ofa.remote.HeadlessStateTest` | normal | Sonnet medium / Opus medium |
| H7 | none | Cold boot with linger: the phone connects before login; a refused action; pairing by an SSH code; the login hand-off with the pre-login history shown; logout goes headless and keeps running; turning it off; without linger, logout ends the service. | manual, by the user | – | user |

Order: H0 (done) → H.S0 (after P0.T4) → (**H1** after P1.T2 **∥ H4**). **H2** after H1 and P0 (it applies P0.T1's policy column; it does
not wait for P3). **H2b** after H2. **H3** after H1 (both touch `app.rs`). **H5** after H3 (both
touch `control/protocol/app.rs`). If P3.S0 has not landed, H5 creates `control/remote_class/app.rs` with only the `autostart` arm, and P3.S0 keeps it.
**H6 ∥ H2..H5** (Android only). H7 last. H1 no longer edits `remote/watchdog.rs`, but it edits `remote/pump.rs`, so it runs after P1.T2
(review round 2 G). H2 edits `remote/api.rs` and `remote/api/router.rs`, so it never runs at the same
time as a P1 or P3 task that edits them.

### H0 findings (2026-12-28)

Source: `docs/plans/2026-12-28-h0-results.md`. Every display in the spike was private: a headless
gnome-shell and Xwayland. The build was debug, on a loaded machine.

Blockers, now part of H3/H4:
1. **Quit mode.** gpui quits by itself on the last window close (`QuitMode::Default` on Linux).
   H3 uses `QuitMode::Explicit` and keeps OFA's own quit paths; there is a test row in H3.
2. **Display loss exits with status 0, and there is no callback.** H4 keeps `Restart=always`. H3
   goes headless proactively when logind reports the session closing.
3. **A silent compositor hangs the UI thread** in `WaylandConnection::attach`, which has no timeout.
   H3 probes off the UI thread with a deadline before closing any window, and stays as is on
   failure.

Measured gaps (debug, under load; an upper bound until a release run):

| transition | gap |
|---|---|
| Wayland → headless | about 0.3-0.8 s (external 0.4 s) |
| headless → Wayland, after the first | about 0.5-1.3 s |
| headless → Wayland, first in the process (wgpu adapter and Vulkan init) | about 3.6-5 s |
| headless → X11, first | about 1.5 s |

The gap is dominated by opening the window on the new display (GPU context and first frame). Herdr
reconnect takes about 100-200 ms.

Deferred (not planned; never patch gpui or Herdr):
- **Re-exec in `main`** after `Application::run` returns without an explicit quit, to avoid
  `RestartSec`. It re-binds the remote port and the control socket.
- **Upstream gpui PR** asking for a display-lost callback, or for the Linux platform to go headless
  on a connection error. It would be justified, but it is optional.

Open items:
- `next_tab` and `previous_tab` through `/api/command` answered `{"queued":true}` but did nothing,
  headless and on the private compositor. It is not established that this is headless-only. Check
  it on a real desktop, and fix it as its own bug if it reproduces there.
- Idle stalls in debug under load: 7.8 s, 4.0 s and 1.7 s, plus one 2.9 s `open_window`. The cause is
  unknown (load, or blocking work in `HerdrWindow::new`). Re-check in release before H3 relies on
  timer precision.
- `DBUS_SESSION_BUS_ADDRESS` is not in gpui's `GraphicalEnvironment`; H3's hand-off carries it.
- Release gap measurement (sets H3's 503 retry hint), `XDG_ACTIVATION_TOKEN` focus after login, and
  a real login and logout (H7).

## Open questions and decisions

### Decided (user 2026-12-27)

- **Q3/Q4 Confirmation of destructive and outward actions: decided (user 2026-12-27).** "The phone
  also confirms by itself". When a phone or a controlling PC asks for one, the caller confirms
  it, not the target computer: the phone's own confirm, or the controlling PC's window dialog.
  - Covered: close workspace/window/detach/quit, remove a worktree (and task tidy), restore a
    checkpoint, kill a process, push, create a PR, PR comment/review/queue, and Kubernetes and Argo
    CD changes.
  - Not covered (default, not asked): SSH port forward, updates, agent message approval, fan-out
    beyond the task limits, root and Docker clean up. These open the PC's dialog.
  - Credential and permission rows stay refused remotely (Q5).
  - Never through an `ofa` flag.
  - Implemented by tickets (Approach 3, P3.T6).
- **Q9 Pairing without the peer's screen: decided (user 2026-12-27).** `ofa remote pair-code`, run
  over SSH, prints a code to that terminal only (P1.T5).
- **Q13 Remote before login: decided (user 2026-12-27).**
  - Remote control is allowed before login. It is a switch in the autostart dialog, on by default.
  - Before login only the automatic clean-up schedule runs on its own. Anything that needs a
    confirmation waits for login. This also settles Q11.
  - **Q13a (default, not asked):** a remote confirm made before login is refused too. Destructive
    and outward actions wait for login even when the caller confirmed.
- **Q14 Herdr at boot: decided (user 2026-12-27).** The boot service may start `herdr server`, with
  an AGENTS.md exception (E3). No `herdr update` before login (this settles Q15).

### Drafted AGENTS.md lines (E2 lands with P1.T6, E1 with P3.T4, E3 with H5; AGENTS.md not edited now)

- **E1 (remote confirm; under "Command Line" after the 2026-12-26 exception):** "Exception (user
  decision 2026-12-27): a paired phone, or a paired PC reached over an SSH forward to this
  computer's loopback, may confirm on itself these destructive or outward actions it asks of this
  computer: closing a workspace or window, detaching or quitting, removing a worktree (including a
  task worktree clean up), restoring a checkpoint, killing a process, pushing, creating,
  commenting on, reviewing or queueing a pull request, and changing Kubernetes or Argo CD resources.
  - It holds only for an approved device paired with a token (a pairing made with an SSH-issued
    code is approved in a dialog on this computer after login), while `terminal_secret` is set and
    sent, and while `allow_remote_confirm` is on. That setting is off by default and is turned on
    only in a dialog on this computer. OFA keeps that confirmation in its state file, and any
    turn-off clears it, so a config edit does not turn it on.
  - The computer answers with a single-use, short-lived confirmation that names this host and the
    exact action, bound to the target it resolved. The caller's confirm (the phone's own dialog,
    or the controlling PC's window dialog) shows that text. The computer checks every gate and
    the target again before acting, and runs it inside the app, not through the control socket.
  - It is never given through an `ofa` flag, a file, the control socket or an MCP call.
  - Credentials, pairing, permission flags and host keys stay refused for remote callers.
  - SSH port forwards, updates, agent message approval, fan-out beyond task limits, and root,
    Docker volume and container clean up still confirm on this computer.
  - Before login every such action is refused.
  - This replaces the clause 'cleaning up task worktrees still confirms on the computer' in the
    2026-12-22 limits exception, for remote confirms only."
  P3.T4 edits that 2026-12-22 line in the same change (review #12).
- **E2 (peer = phone; under "Command Line"; reworded after review round 2):** "Exception (user
  decision 2026-12-25): another computer's OFA paired as a peer has the same rights as a paired
  phone, under the same settings. A device is a peer only when it paired through the dedicated
  peer listener on this computer's loopback (reached over an SSH forward), or with a code issued
  over SSH. Its token works only on that listener. A device paired with an SSH-issued code has no
  phone-exception or remote-confirm rights until it is approved in a dialog in Settings on this
  computer (H2 adds the check that a user is logged in). Where the phone would confirm, the controlling computer confirms in its own window dialog,
  never through an `ofa` flag, a file, its control socket or an MCP call."
- **E3 (Herdr at boot; under "Protocol And Safety", right after the line "The normal app never
  installs, starts, stops, or upgrades a personal daemon ..."):** "Exception (user decision
  2026-12-27): when the user has turned on start at boot in Settings, with a confirm, the
  `ofa --headless` user service may start `herdr server` the way a normal launch does, detached,
  with `KillMode=process`, so terminals outlive the service. It never stops, installs or upgrades
  Herdr; `herdr update` waits for the login hand-off."

### Defaults, not asked

- **Q1 (default, not asked):** E2 wording as drafted.
- **Q2 (default, not asked):** `/api/control` runs classified `ofa` commands as the parity engine.
  It has no switch of its own; the existing flags plus `allow_remote_confirm` apply. Earlier phone
  exceptions stay on their typed routes.
- **Q5 (default, not asked):** credential and permission rows (18, 45, 49 secrets, 62, pairing
  others) are always refused remotely.
- **Q6 (default, not asked):** no mirroring of PC dialogs on the phone.
- **Q7 (default, not asked):** peer GUI = native panels with a peer source (P5) +
  `ofa remote peer run` + the SSH device for terminals. The PWA is not grown, and there is no PWA tab
  for peers (review #18).
- **Q8 (default, not asked):** a peer may target the peer's own SSH hosts, but not relay on to
  further peers.
- **Q10 (default, not asked):** the terminal secret for a peer is asked in a GUI prompt on the
  controlling PC and kept in memory only.
- **Q11 (settled by Q13):** before login only the automatic clean-up schedule runs on its own.
- **Q11b (default, not asked):** the phone does not clean up SSH devices (row 37 stays missing)
  until the user extends the 2026-11-29 exception.
- **Q12 (default, not asked):** at login, the process, remote server, tokens, task runners and peer
  links survive. The window reconnects to Herdr, and calls during the switch get a retryable 503.
- **Q15 (settled by Q14):** `herdr update` runs at the login hand-off, never before.
- **Q16 (default, not asked; reworded after review #9):** the permission flags (`allow_terminal`,
  `allow_approve`, `allow_merge`, `phone_cleanup`, `allow_remote_confirm`) stay global, one model for
  phones and peers, as today (`Device` has no flags). The only per-device bit is `approved`. A
  device paired by an SSH-issued code (every headless or remote peer pairing) starts unapproved:
  read, act and terminal only, until a computer dialog after login approves it. No per-device flag
  set is built.
- **Q17 (default, not asked; reasoning corrected after review #18):** the loopback listener is
  open only while `peer_link` is consented on (Settings > Remote "Allow other PCs over SSH",
  state-file confirmation, off by default). Other local accounts can already reach a tailnet or LAN
  bind, so the gain is small. The real reason is to keep a second listener closed for phone-only
  users. On the controlling PC, P2.T2 prefers a Unix-socket forward (0600), so other local accounts
  cannot use its forward port.

## Review round 1 resolutions (2026-12-27)

All items were accepted; none was rejected. Spot-checked against the code: `error.rs` is 992 lines;
`app.rs:484-491` quits on the last window; `remote/api/gate.rs:33-45` asks no secret on a tailnet or
loopback bind; `control/client.rs:117-121` builds `Caller` from the environment.

| item | where fixed |
|---|---|
| 1 confirmed entry reachable over the socket | Approach 3.2; P3.T2 (ticket is a JSON field); P3.T6 (in-process `ConfirmedAction`, serde test); P4 RC tests `remote/tests/confirmed_<group>.rs` |
| 2 pair-code lets a local process pair | P1.T5 (SO_PEERCRED, root `sshd` ancestry, not Herdr, refuse MCP, redacting `Debug`, tests); P1.T4 `approved`; risk 4 |
| 3 config edit enables `allow_remote_confirm` | P3.T6 and P1.T2 consent pattern with tests; E1 |
| 4 secret not required | P1.T4 (peer writes need the secret); P3.T6 (the secret is checked at both steps); P2.T5 (Q10 prompt) |
| 5 hand-listed pre-login refusals | P0.T1 `PreLogin` column and its test; H2 applies it; `/api/pair` is `AllowSshCode` |
| 6 hand-off quits, no rollback or logout path | H0, H3 (suppressed quit, rollback, display lost), H2 (logind), H4 (`Restart=always`, `RestartSec`), H5 (Quit under the service) |
| 7 P3 needs P2 | phase table and the P3 header |
| 8 ticket binding | Approach 3.1-3.2; P3.T6; P3.T3 (bounded dialog text); P3.T2 (branch on `error`) |
| 9 client-set kind | P1.T4 (kind from origin and listener; peer token only on loopback); Q16 reworded |
| 10 relay runs CLI code in the app | P3.T1 (`--repo`, `remote` family refused, `wait` refused); P3.T2 (`Context::for_relay`, `relay_as`, output cap, cwd canary) |
| 11 `error.rs` near the limit | P0.T4 |
| 12 2026-12-22 task worktree line | E1 last bullet; P3.T4 |
| 13 P4 shared files | P4 header (only S0 edits them); Approach 4 list; P4.D moved to lane 3 |
| 14 missing tasks | H2b (pre-login history); P2.T5 (peer secret) |
| 15 parallel overlaps | P1 single ordering statement; H1 no longer edits `watchdog.rs`; T5 after T4 |
| 16 docs after code | P1.T6 (E2 and `pair-code` docs); E3's section named, and it never stops Herdr |
| 17 unit details | H4 (`WantedBy`, asserts); H5 (enable without `--now`, turn-off semantics, quoting, stale path, linger); H3 (`login_env` refresh); H5 classifies `autostart` as refused |
| 18 PWA token exposure | P2.T3 (no PWA tab); P2.T2 (Unix-socket or fixed-port forward); Q17 |
| low: keep-sorted fallbacks | P0.T1 (unsorted, order kept) |
| low: `ofa peer run` naming | `ofa remote peer run` (P3.T3, P2.T4) |
| low: `Run` names outside `ALLOWED` | P3.T1 (`Refused(NotAllowed)`) |
| low: ticket expiry during a dialog | P3.T3, P3.T5 (re-issue on `ticket_expired`) |
| low: single pairing slot | P1.T5 (second slot, 5 tries per code) |

## Review round 2 resolutions (2026-12-27)

All items were accepted; none was rejected. The code references were checked:
`control/client/local/processes.rs:140`, `control/client/browser.rs:120`,
`control/client/local/review.rs:55` and `control/client.rs:158,183-184` read `HERDR_*` directly;
`Context` is built at `mcp.rs:155`, `control/client/app.rs:94` and `control/client.rs:367`;
`current_dir()` is used by eight `control/client` files; `login_env.rs:105` is a `OnceLock`; the
i18n files are listed in `i18n.rs:87+`.

| item | where fixed |
|---|---|
| A per-route policy and approval | P0.T1 (`RouteSpec` with `PreLogin` and `Approval` in every group's `ROUTES`; reviewed `Any` list; test over every table); P3.T2b (per-class policy inside the relay, with a matrix test) |
| B confirmed action on the UI thread | P3.T6 (the UI thread only verifies; the action runs on the background executor; `202 started` and an id; outcome to history and events; `409 target_changed, ran:false`); P3.T3, P3.T5 handle it |
| C caller and base dir | P3.T2a (`CallerSource`, `base_dir`, injected `EnvReader`, all direct reads and construction sites listed, no `set_var`/`set_current_dir`); P3.T1 (`processes` needs `--pane`) |
| D downgrade fails closed | P1.T4 (`remote-devices-ext.json` for unapproved, SSH-origin and peer devices; downgrade test) |
| E pair-code details | P1.T5 (approval is the boundary, the ancestry check is defence in depth and the `ssh localhost` bypass is noted; PID captured at accept in `control/socket.rs`; `/proc` walk off the UI thread; `sshd-session` accepted; injected process table) |
| F Peer derivation | P1.T2 (dedicated peer listener on `peer_port`; the main listener is never tagged Peer); P1.T4 |
| G ordering and scaffolds | H5 / P3.S0 `autostart` arm (whichever lands second); H1 bind retry in `pump.rs` after P1.T2; H.S0 after P0.T4; ticket `LoginState` test by whichever of P3.T6 and H2 lands second; P4.A/B/D/E/F/H rows aligned (RC in `remote/confirmed/<group>.rs` with a `confirmed_<group>` test); `mod` lines for `peer_consent`, `pair_origin`, `peer_secret`, `secret`, `peer_confirm`, `context_env` in the S0 tasks; i18n: a new `peer.tsv` (P1.S0) for P2.T5, P3.T3 and P3.T6, so P2.T3 (`menu.tsv`) and P2.T5 no longer collide, and Settings rows use `settings.tsv` |
| H secret must match | P1.T4 (peer non-GET needs `secret_gate` to pass); P3.T6 (checked again at redeem) |
| low: expiry clocks | P3.T6 (`Instant` and wall clock) |
| low: same ticket, other args | P3.T6 test |
| low: `login_env` lock | H3 (`OnceLock` → `RwLock`) |
| low: stop now | H5 (`systemctl --user stop ofa.service`) |
| low: E2 wording | E2 rewritten |

## Review round 3 notes (2026-12-27)

Round 3 found no blocking issues. Its high items and notes were folded in:

| item | where |
|---|---|
| 1 forward to `peer_port` | P1.T2 (`port.checked_add(1)` default); P1.T4 (`remote status --json` reports `peer_port`); P2.T1 (stored); P2.T2 (learned over SSH, forward to `127.0.0.1:peer_port`) |
| 2 act only on the verified snapshot | P3.T6 (explicit `<sha>:refs/heads/<branch>` and `--force-with-lease`, pidfd, `resourceVersion`, worktree re-check under a per-target lock, per-target serialization); each P4 `confirmed_<group>` test |
| 3 secret set and matching | P1.T4 (`is_set()` and header; test with the secret unset on a tailnet bind) |
| 4 agent- or command-starting commands are `Terminal` | P3.T1 (routine run, fan-out, retry, gate run, scripts, task start; test) |
| 5 routes missing from `ROUTES` fail closed | P0.T1 (dispatch from specs; unknown path → 404; one probe per group) |
| note: `MAX_DEVICES` | P1.T4 (counts both files; test) |
| note: `/api/stop` | P0.T1 (`Any` and pre-login `Allow`: it only stops autopilot) |
