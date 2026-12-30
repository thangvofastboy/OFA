# Command line

`ofa` is also a command line for the running OFA. Herdr's own
`herdr` CLI drives the daemon: workspaces, terminal tabs, panes, agents,
worktrees, and notifications. `ofa COMMAND` covers what only this
client knows or draws: its windows, its own tabs (pages, code, reviews, the
orchestrator, Devices, the agents grid), worktree notes, checkpoints, forwarded
ports, and its settings.

Commands reach the app over a socket of its own,
`$XDG_STATE_HOME/herdr/gpui/control.sock` (default `~/.local/state/`), which
only your user can open. An agent on an SSH host has no path to it; there,
the app's shim at `~/.local/state/herdr/gpui/bin/ofa` offers
`browser open` and `browser reload` through Herdr workspace metadata (see
[remote agents](../crates/ofa/README.md#letting-agents-open-pages)),
and every other command exits 8. A few commands work from files alone and
need no running app; they say so below.
Windows builds have no control socket yet: commands that need the app exit 8.
An AI client can call the same commands as tools through `ofa mcp`
([MCP](#mcp)), once the user turns it on.

```sh
ofa --help              # every command
ofa COMMAND --help      # one command
```

## Options and output

Every command accepts:

- `--json`: print one JSON document instead of text. Errors become
  `{"error": {"code", "message"}}` on standard output.
- `--window ID`: act in that window (IDs come from `window list`). By default
  a command acts in the window showing the caller's workspace
  (`HERDR_WORKSPACE_ID`, which Herdr sets in every pane). When no window shows
  it, as for a session the app does not show, the command exits 5 rather than
  act on another session's window. Outside Herdr, it acts in the frontmost
  window.

The caller's pane, workspace, and daemon come from environment variables the
caller sends about itself, so caller identity is not a security boundary: any
local process under the same user can send another pane's values, and
`env -u HERDR_SOCKET_PATH` changes what a command reports. They choose which
window or pane a command acts in and never grant more than the user's own
access. What would be risky to run on request still opens the app's own dialog,
where the user confirms.

| Exit | Meaning |
| --- | --- |
| 0 | Done |
| 1 | Refused or failed |
| 2 | Invalid arguments, or an address or file that cannot be shown |
| 3 | OFA is not running |
| 4 | Nothing yet: no notes, no event, no pull request, condition not met |
| 5 | The window, workspace, tab, host, or file is not there |
| 6 | A dialog is open in the window, or the app is busy |
| 7 | The app did not answer in time |
| 8 | Not available on this platform or in this version of the app |

## Commands

### App and windows

| Command | What it does |
| --- | --- |
| `status` | Whether the app runs, its version and control protocol, windows, and hosts |
| `app focus\|hide\|quit` | Bring the app forward, hide it, or quit it (Herdr keeps running); under the start at boot service, quit goes headless |
| `autostart [status]` | Whether OFA starts at boot (Linux): the service, whether it runs, lingering, and remote control before login |
| `autostart enable\|disable` | Open the start at boot confirm in Settings on this computer; nothing changes until the user confirms there |
| `window [list]` | Windows with their IDs, size, workspace, and hosts |
| `window new [--session NAME]` | Another window, of your own Herdr session or a named local session |
| `window focus ID` | Bring a window forward |
| `window fullscreen [on\|off\|toggle]` | |
| `window size [WIDTHxHEIGHT]` | Print or set the window's size; windows cannot be moved |
| `window detach\|reconnect` | Detach from, or reconnect to, the selected host |
| `window close [ID]` | Remote-confirm only (refused locally): close an OFA window |
| `workspace close ID` | Remote-confirm only (refused locally): close a workspace; the confirm names its host |
| `worktree remove ID` | Remote-confirm only (refused locally): remove a clean linked worktree of this computer's own Herdr (a worktree on an SSH host is refused). The removal is handed to Herdr, so the answer is `202 {"started", "ran": false, "queued": true}` |
| `task tidy ID` | Remote-confirm only (refused locally): remove merged, clean worktrees of root task `ID` |
| `ui sidebar\|statusbar [on\|off\|toggle]` | For this window and session |
| `ui font-size +\|-\|reset\|POINTS` | The terminal font size for this session |
| `run COMMAND` | An app command by its `[keybindings]` name, as the palette runs it. Run from inside Herdr (an agent's pane), commands that would go straight to the daemon against the window's focused pane, tab or workspace (clear, close, split, new tab, and the like) are refused, since that focus may not be the caller's: use the `herdr` CLI for your own pane |
| `commands` | The names `run` accepts (no app needed) |

### The app's own tabs

| Command | What it does |
| --- | --- |
| `tab [list]` | Pages, code, reviews, the orchestrator, Tasks, Devices, and agents grid tabs with IDs (kind `agents`) |
| `tab focus\|close ID` | |
| `browser open\|reload\|feedback` | See [browser tabs](../crates/ofa/README.md#browser-tabs) |
| `browser list` | Page tabs only |
| `browser navigate ID URL` | Load another address in a page tab |
| `browser back\|forward ID` | |
| `browser text ID` | The page's visible text |
| `browser screenshot ID [PATH]` | A PNG of the visible page, at most 2000 px a side (macOS); omit `PATH` to return bounded inline base64 PNG bytes |
| `code open FILE[:LINE]` | A code tab at a line, where the file can be edited and saved |
| `code edit FILE[:LINE]` | Your terminal editor, in a new pane beside yours |
| `code read FILE [--repo PATH] [--start N] [--lines N]` | Bounded UTF-8 excerpt (up to 400 lines / 32 KiB) inside a checkout, rejecting escapes and binary files. From a paired device it passes the terminal gate, `--repo` must be the Git top-level of a folder open in a pane (never the home folder), and paths into `.git/` or secret-like names (`.env*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*`, `credentials*`...) are refused with `secret_path` |
| `devices` | The Devices overview |
| `grid [open]` | The agents grid of your workspace: a live preview of each running agent's screen. A second call brings the same tab forward; close it with `tab close ID` |
| `orchestrator [--repo PATH]` | The orchestrator of your checkout, or of PATH |
| `orchestrator items\|issues\|prs` | What it last synced, from its local database (no app needed) |
| `retry RUN [--repo PATH]` | Open the dispatch dialog again for the issue of an ended run, in the orchestrator of the window that lists it. The extra instructions start with what the run's failed gates found (OFA's ledger keeps the first three findings of each failed round), and the branch name is one no other branch has. The app dispatches nothing until the user confirms the dialog |
| `digest [--company SLUG] [--since YYYY-MM-DD]` | What happened for the chosen company (or SLUG) from local midnight today or the date: estimated spend of each member, the runs' timeline entries counted by kind, and the proposals waiting for you (no app needed). A merged run is deleted once the budget periods holding it end, so an older `--since` no longer counts its entries and spend |
| `timeline RUN [--repo PATH] [--after SEQ] [--limit N] [--find TEXT]` | What OFA recorded for an agent run: dispatch, prompts, checkpoints, review notes, merge, stop. The newest entries, or those after SEQ; `next` in `--json` continues; `--find` keeps, of those, the entries whose kind, actor, or details hold TEXT. A merged run's timeline is deleted once no budget period still open holds any of its activity. Exits 4 when there are none (no app needed) |
| `cost [--run ID] [--repo PATH] [--since YYYY-MM-DD]` | Estimated agent spend from Claude Code and Codex transcripts, on this machine and on the SSH hosts runs were dispatched to: the total, each model, and each run with its host (`local` or the SSH destination; matched by its worktree, the rest unattributed, per repository and host). List-price estimates; override prices in `pricing.toml` beside `config-gpui.toml`. A merged run's samples are deleted with the run once no budget period still open holds them, so older spend is no longer summed. Exits 4 when nothing was recorded (no app needed) |
| `review [--against REV \| --commit REV] [--repo PATH]` | The review of your workspace's changes (or `--repo`'s open workspace): uncommitted, or as it was last shown; `--against` compares the working tree with a branch, tag, or commit, uncommitted work included; `--commit` shows one commit's own changes against its parent. REV is a name or expression such as `HEAD~3`, never an option, range, or path |
| `review verdict approve\|changes\|ready --run ID [--repo PATH] [--note TEXT]` | Record a verdict on a run in OFA's ledger, moving its review state (`ready` hands it to review). From a Herdr pane in a run's worktree you act as that run's company member, whose role needs `review`; a run's own agent may only mark it ready. The company's policy decides, and a refusal is recorded in the run's timeline and exits 1 (no app needed) |
| `gate status --run ID [--repo PATH]` | Where each quality gate of a run stands (end-to-end tests and code review): pending, running, fixing, passed, failed with its round and findings, or error, as OFA's ledger recorded it. Exits 4 when no gate has run on it (no app needed) |
| `gate run checks\|e2e\|review --run ID` | Start one gate on a run an orchestrator of the window lists, as its Run gates button does: the repository's check command, `npx e2e` or `ocr` runs in the run's worktree, and a failure sends the run's agent a fix task, up to the company's `max_rounds`. The company's policy decides each step, and one its matrix sets to `confirm` waits for you in the app. Runs on this machine only; a run on another host is refused as not supported yet |
| `guard [status] [--repo PATH]` | Where the optional pre-push guard stands in each linked worktree of PATH's repository (default: the current directory's): `installed`, `absent`, `foreign` (a `core.hooksPath` you set, which OFA never replaces), or `error`, whether the run's company turns it on (`[guard] pre_push`), and the OFA run working there. Exits 4 when there is no linked worktree (no app needed) |
| `guard check-push --config PATH` | What the managed pre-push hook runs, with Git's ref lines on standard input: refuses a push to a protected branch unless the run's member has a role with `push = "any"` (a role with `push = "none"` pushes nothing), records the refusal in the run's timeline, and exits 1. A hook is advisory, since `git push --no-verify` skips it: keep GitHub branch protection on (no app needed) |
| `budget [status]` | The chosen company's estimated spend in its budget period against its soft and hard budgets; past the hard budget agents may not start new work. A merged run is kept until its period ends, so the spend stays complete. Exits 4 when the company sets no budget (no app needed) |

### Worktrees and agents

| Command | What it does |
| --- | --- |
| `notes [list]` | Every worktree note |
| `notes get\|clear [--workspace ID]`, `notes set [--workspace ID] TEXT` | The note on your checkout (its repository and branch), or workspace ID's; a paired device names the workspace |
| `feedback [--wait S]` | Notes the user sent your pane from pages, reviews, or terminals |
| `checkpoint [list]` | Checkpoints of the current directory's checkout, newest first (no app needed) |
| `checkpoint create [LABEL]` | Take one now (no app needed) |
| `checkpoint diff A [B]` | What changed between two, or since one (no app needed) |
| `checkpoint restore [ID]` | Open the checkpoints dialog; you confirm there |
| `scripts [list]` | The repository's `.herdr/worktree.toml` scripts (no app needed) |
| `scripts setup\|run` | Run one in a new tab; an unseen script still asks first. Setup first copies the ignored files `.worktreeinclude` names from the main checkout. Archive removes the worktree, so it stays behind the app's delete dialog |
| `teleport --to HOST` | Open the teleport dialog for your linked worktree, reviewing HOST; you confirm there |
| `fan-out PROMPT [--agent KIND[:N]]...` | Open the fan-out dialog prefilled; you start it there |
| `persona [list]`, `persona show ID` | The bundled agent personas, or one's role text as an agent receives it (no app needed) |
| `company [list]`, `company show [SLUG]` | The company profiles in `companies/` beside `config-gpui.toml`, which one agents work for, and one's repositories, goal, roles, members, budgets, and permission levels (no app needed) |
| `company generate DESCRIPTION [--name NAME]` | Claude Code drafts a company from a description of the business and writes it, never over an existing one; only roles, agents, handoffs, goal and budgets are kept (no app needed) |
| `company templates`, `company init TEMPLATE [--name NAME]` | The starting companies (software teams such as `dev`, `dev-fullstack`, `dev-devops`, `dev-qa`, and others for marketing, support, sales, content, research, and more; the command lists them all), and a new company file written from one, never over an existing one (no app needed) |
| `company use SLUG` | Work for SLUG, or `default` for the implicit company; a running app follows within seconds (no app needed) |
| `org [list] [--company SLUG]` | The chosen company's organization chart, each member under its manager (no app needed) |
| `routine [list] [--company SLUG]` | The chosen company's scheduled routines: schedule, on or off, next run, and when each last came due (no app needed; exits 4 with none) |
| `routine run NAME [--company SLUG]` | Open the routine's dispatch dialog, filled in, in its repository's workspace (else yours); you confirm the dispatch there |
| `assist code\|condense\|classify\|decide\|explain\|summarize [--company SLUG]` | Ask the company's helper model (Haiku by default, only when `[assistant] enabled = true`) to prepare the text on standard input; escapes are stripped and secrets masked first, and the model gets no tools (no app needed) |
| `remote [status]` | Whether remote control from a phone is on, where OFA listens, whether a phone may approve, the peer listener's port when `peer_link` is set and, when OFA runs, whether that listener serves or why not (for example its port is in use), and each paired device with its kind (`phone` or `computer`) and whether it is approved (no app needed; never prints a code or token) |
| `notebook [list] [--kind K] [--find TEXT] [--all]`, `notebook show ID` | The notes, prompts for an AI, and tasks kept as Markdown files in the `notebook` folder beside the config; pinned first, then the newest. Done tasks are left out unless `--all`. Exits 4 when none match (no app needed) |
| `notebook add [--kind K] [--title T] [TEXT]`, `notebook done\|reopen\|pin\|unpin\|rm ID`, `notebook path [ID]` | Add a note (text from the arguments, else standard input), finish or reopen a task, pin, delete, or print the folder or a note's file. The Notes tab of the orchestrator shows the same folder |
| `discord [status]` | Whether the Discord link is on, whether a bot token is saved, and how many users may give orders (no app needed) |
| `discord token` | Save the bot token read from standard input in the system keyring; never printed. `discord forget` removes it |
| `discord enable`, `disable` | Turn the link on or off in `ofa-discord.toml`; OFA reads it when it starts |
| `discord allow USER_ID`, `disallow USER_ID` | Who may type into an agent from Discord. With nobody allowed the bot obeys no one |
| `discord link CHANNEL_ID`, `unlink` | From an agent's pane: link its tab to a channel, so allowed users' messages there are typed into the agent and its status changes are posted back. Asks in the app first; the link exists once you confirm. Lasts until OFA quits |
| `remote open` | Open the app's remote-control window, where a phone is paired with a code only that window shows, and removed |
| `remote pair-code` | A pairing code for another computer's OFA, printed only to this terminal. Linux only. Refused unless the peer link is on and serving, the shell descends from a root `sshd` or `sshd-session` and not from Herdr or OFA, and the request is not relayed by MCP. The code works once, for two minutes and five tries, and only on the peer listener. The computer it pairs is a peer that starts unapproved until approved, after a confirm, in OFA's Settings on this computer. The client address in `SSH_CONNECTION` is sent along and shown there as reported, not verified |
| `remote peers` | The computers this one paired with to control: name, the SSH device it is reached through, and when it paired, read from `peers.json` (no app needed; never prints a token). `--json` gives `{peers: [{host, name, paired, paired_with, peer_port}]}` |
| `remote peer run NAME -- WORDS` | Runs `ofa WORDS` on the paired computer NAME (its name, or the SSH device it is reached through) through this computer's running OFA, which reaches it over SSH and its peer listener, and prints that command's `--json` output. The other computer classifies the words: reads and small actions run; terminal commands need its terminal secret key, entered for that computer in Devices here; what needs a confirm answers `confirm_on_computer`, unless that computer lets paired devices confirm, when this computer's front OFA window asks (click-only Yes) and this command prints that it waits there; the rest is refused with a reason. A `--repo` must be a checkout open in a pane there. Flags after `--` belong to the command. A refusal names the other computer and its reason, and exits with the code of the table: unsupported for one it will not run there, refused for bad words, busy while it waits for login. |
| `db [list]` | The saved database connections in `databases.toml` beside the config: name, kind, and where each points (no app needed; never prints a password) |
| `db open NAME` | Open the connection's own client (`psql`, `mysql`, `sqlite3`, `redis-cli`) in a new tab of your window, with its saved password from the system keyring. Connections and their SQL files are managed in the Databases panel |
| `db test NAME` | Whether the database answers, asked by its client on this machine with the saved password; prints how long it took, or the client's error |
| `autopilot [status]` | The chosen company's autopilot mode (`off`, `supervised`, or `auto`), how many proposals wait for approval, and its last plan (no app needed) |
| `autopilot queue` | The proposals waiting for approval, each with its reason, member, persona, repository, and issue (no app needed; exits 4 with none) |
| `autopilot stop` | Emergency stop: the running app turns every company's autopilot off at once and clears the waiting proposals |
| `claude [status] [--pane ID]` | The Claude Code session of a pane (default `HERDR_PANE_ID`): model, context used and free, the autocompact buffer, an estimated split (system prompt and tools, memory files, skills, messages; one total when the session was resumed or compacted), the config profile (`unknown` when profiles share a projects folder), memory file and skill counts, and configured MCP connectors (name, scope, transport; never env or headers) with notes for unreadable config. Estimates are marked `≈`, a window inferred from usage `≥`; `--json` marks the split `estimated`. Read once on a background thread, within 10 seconds; needs the window to show this machine's own session. Exits 5 when the pane runs no Claude session or has no reply yet (or the window shows another session), 1 for a bad pane ID (an invalid request, as in other families) or a window of another computer, 7 when the read times out |
| `claude activity [--pane ID]` | What the pane's Claude Code session does beside its conversation, read from the last 1 MiB of its transcript and the ends of its newest sub-agent transcripts, and also its 16 newest sub-agents from the session's `subagents/` folder, a teammate's state read from its own transcript: the plan of its latest `TodoWrite` (steps with status), its sub-agents (`Agent` calls) and background shells (`Bash` with `run_in_background`), running first, each with its label, how long it ran and whether it is running, done, failed or stopped, and the files its `Edit`, `MultiEdit`, `Write` and `NotebookEdit` calls changed, its sub-agents' included (newest first, at most 50). Lists hold at most 50 items, labels 120 characters. `--json` returns the arrays with a `counts` object. Same window, timeout and exit codes as `claude status`, except that a session with no reply yet still answers |
| `claude open` | Open the Claude session drawer; an open one is left as it is, and it closes the Clean up drawer (refused with exit 6 while Clean up runs a command as the administrator). Needs the window to show this machine's own session |
| `favorite on\|off [--pane ID]` | Star the agent in a pane (default `HERDR_PANE_ID`), so the agents panel and the phone list it first under Favorites, or unstar it. `on` needs an agent running in the pane on the host the window shows; `off` also takes a starred pane whose agent has exited. `--json` prints `{"pane", "favorite"}`. Exits 5 when no agent runs there or the window shows another session, 1 for a bad pane ID |
| `favorite [status]` | The panes starred on the window's host, the oldest first (`--json`: `{"panes": [...]}`). A host's favorites are dropped when its Herdr restarts, as pane IDs start over |
| `cleanup open` | Open the Clean up drawer in the window, which scans this machine for merged worktrees, build caches and project artifacts across the home folder, dev tool caches, logs, snap leftovers, Docker leftovers, and, on Linux, running Docker containers that look unused. Returns at once; an open drawer is left as it is, since closing it would cancel a scan or removal that runs. The window must show this machine's own session, else exit 1; a new drawer whose scan cannot start, as while another window scans, also exits 1 |
| `cleanup [status] [--wait S]` | What the drawer holds, without starting or opening anything: `closed`, `scanning` (with its phase), `removing` (with `command`, the line of the program it runs, while one runs), `starting` (a clean up a paired phone confirmed or an automatic clean up asked for, with `requested_by` (`phone` or `auto`; absent from an older app, which only counted down for phones), the phone's `device` name (`this computer` for an automatic one), and `starts_in` seconds left before it runs, while it can still be cancelled in the drawer; an older app never sends it), `failed` (with a `reason` key), or `report`. A report lists each group (worktrees with why each is kept, build caches, Docker as `local`, `remote`, `not_installed` or `not_responding`, and `home` and `system`, which the text leaves out while they are empty) with at most 50 lines (25 for `home` and `system`), the group's `count`, `total` (`at_least` when a size is a lower bound, `up_to` when one is an upper bound, such as the journal's or a hard-linked home entry's; the text prints that as `up to`), `incomplete`, and `truncated`. After a removal the report also has `last_removal`: `freed` (`bytes` and `exact`), `at_least` and `up_to` (each present only when true: a lower bound, an upper bound, and both together an estimate either way; an older app sends neither, and its inexact `freed` is a lower bound), `skipped` (items left alone because they changed) and `pending` (worktrees Herdr has not yet removed), and, from this version, `report`: `freed` (one `{"group", "size"}` per group that freed anything), `skipped` (at most 20 `{"name", "reason"}` items not removed, worktrees Herdr still has to remove included, with `more_skipped` counting the rest), `unconfirmed` (items an SSH device may already have removed: neither removed nor left, listed first within the same 20, with `more_unconfirmed` counting the rest; both absent when there are none, and the text lists them under "May already be gone"), and `space` (each disk's `mount` with its free bytes `before` the scan and `after` the run, empty until both are read). A `group` is one of `worktrees`, `caches`, `docker`, `dev_caches`, `app_caches`, `temp_files`, `logs`, `ide_caches`, or a system part: `apt_cache`, `packages`, `snaps`, `journal`, `rotated_logs`, `crash_reports`, `coredumps`, `snapd_cache`. The text prints it as `Last removal freed SIZE; N left alone, M still waiting for Herdr`, with `≥`, `up to` or `≈` before an inexact size. `system_notes` lists each system group that offers nothing and why: `{"status": "not_linux", "part"}`, `{"status": "missing_program", "part", "program"}` (the absolute path that is missing), or `{"status": "failed", "part", "detail"}` (its preview's error), with `part` one of `apt_cache`, `packages`, `snaps`, `journal`, `rotated_logs`, `crash_reports`, `coredumps`, or `snapd_cache`; the text prints them under `System groups not offered here:`, one `  GROUP: REASON` line each. The journal's size is only an upper bound, since vacuuming removes archived files only. A `caches` line has `outside_repo: true` (present only when true; the text adds `, not in a Git repository`) when no Git repository holds the directory: such a cache is listed but not ticked. Its `kind` also covers the project artifacts and dev tool caches the scan finds across the home folder. On Linux the Docker group also lists running containers that look unused, first and before its other lines, one `{"kind": "running", "containers", "name", "project", "uptime_seconds", "why"}` line per compose project (by project and working folder) or lone container: `project` is the compose project, or null for a lone container, `uptime_seconds` is null when unknown, and `why` holds one or more of `orphaned` (its compose project folder under the home folder is gone), `task_ended` (an OFA task whose worktree holds it has ended), `idle` (quiet CPU and network for `docker_idle_hours` of awake time across scans) and `long_running` (up at least `docker_max_uptime_days`). Its item kind is `running_container` (the text says `running container`), and the text prints it as `running NAME (N containers; would be stopped, not removed: REASONS)`. Such a unit is only ever stopped (`docker container stop`), never removed and never with its volumes; the next scan offers it as a stopped container. Only an orphaned one whose folder was not in a Git checkout and has no pane open starts ticked, the AI pick never picks one, and only the computer confirms it. Never offered: `--rm` containers, testcontainers, swarm tasks, containers labelled `ofa.keep=true`, and names in `[cleanup] docker_keep`; `idle` and `long_running` also skip containers with stdin open and the restart policies `always` and `unless-stopped`. A stopped container with restart policy `always` comes back when the Docker daemon restarts. To judge `idle`, the scan writes one file, `cleanup-docker-activity.json` in OFA's state directory. Exits 0 with a report, even one with nothing to clean (`nothing_to_clean`), 4 while there is none (no drawer, scanning, starting, removing, or `--wait` ran out), 1 when the scan failed or the window shows another machine's session, 5 when it shows another session of this machine. A drawer closed while its scan or removal runs hides and the run goes on, still reported here with `"hidden": true` (absent from an older app); `cleanup open` shows it again. A scan the drawer ran on an SSH device adds `"host"` (its SSH target, read from the drawer's pin; absent for this machine and from an older app). It is read only while the window shows this machine's session, such as when that drawer was hidden while its run goes on and the window was switched back; a window showing the SSH device is refused as another machine's session. Its text starts with `SSH device HOST`, leaves out this machine's groups, and says its items are listed in the drawer, where only the person at the computer removes them. `--wait` waits up to S seconds (at most 600) for a scan or removal to finish; with no drawer open it also waits for the user to open one. Docker is `local` only through the system socket, the rootless one in `$XDG_RUNTIME_DIR`, or a named pipe; any other socket, Docker Desktop's under `~/.docker` included, may be forwarded from another machine and is `remote`. Each image is checked for tags just before it is removed, but one tagged in that moment is still removed: Docker has no removal that refuses it |
| `cleanup auto [status]` | What automatic clean up is set to and has done, read from the app's state (the same whichever `--window`): `after_scan`, `schedule` and `ssh` each `on`, `off` or `not_confirmed` (on in the config file but not confirmed in Settings, so it does nothing); `every_hours`, `delay_secs` and `max_gib`; `next` (`{"state": "at", "at", "grace"}` with `grace` true while the app has only just started, `now`, or `off`); `last_attempt`, `last_finished`, and `last_skip` (`{"at", "reason"}`, reason one of `busy`, `countdown`, `drawer_open`, `no_local_peer`, `not_confirmed`, `on_battery`, `other_process`, and for junk process clean up `runs_as_root` and `unsupported`); `running` (`{"id", "kind", "phase", "trigger", "window_title"}`, `phase` one of `countdown`, `scanning`, `removing`, `worktrees`, and for junk `sampling` and `stopping`, while a clean up runs in this OFA, `trigger` null for one you started); `history`, newest first and at most 20 per kind, each with `id`, `at`, `kind` (`files`; `processes` for junk process clean up), `host` (the SSH device, null for this machine), `trigger` (`{"by": "after_scan"}`, `{"by": "schedule"}`, `{"by": "run_now"}` from Settings, or `{"by": "phone_run_now", "device_id"}`), `outcome` (`done` or `cancelled`), `result` (`{"kind": "files", "freed", "left", "removed"}`, or `{"kind": "processes", "stopped", "forced", "left", "memory"}` with `forced` the ones that needed SIGKILL and `memory` the bytes they held), `skipped` (only on a run that passed over an SSH device without deleting: `busy`, `cancelled` when the job's run before it was cancelled, `disconnected`, `in_use` when a running program uses everything it offered, `turned_off` when SSH devices were turned off since the job began or the run was not armed when its pick came back, `unidentified` when its scan named no device id, or `unreachable` when its scan failed), and at most 5 `items` with `more` for the rest, every name at most 300 bytes; and `state_file` (`ok`, `missing`, `bad`, `other_version`, `unreadable`; anything but `ok` or `missing` counts as nothing confirmed). Reads only and exits 0; exits 1 when the app has no state directory. An app from before this command answers `invalid_request` (exit 1) naming the unknown variant `auto` |
| `cleanup junk [status] [--list]` | What junk process clean up is set to and has done, read from the app's state (the same whichever `--window`): `schedule` and `docker` each `on`, `off` or `not_confirmed`; `every_minutes` and `term_secs`; `next`, `last_attempt`, `last_finished`, `last_skip`, `running` and `state_file` as for `cleanup auto`, for the junk job; `history`, junk runs only (kind `processes`); and `platform` (`supported` on Linux, `unsupported` elsewhere). `--list` adds `list`: `{"state": "listed", "candidates", "more"}` from one look that claims and signals nothing, each candidate `{"what": "process", "pid", "name", "age_secs", "memory", "why"}` with `why` one of `closed_pane` (with `kind`: `child_claude`, `dev_server`, `mcp_server`, `test_runner`), `left_by_ofa`, `stray`, or `{"what": "docker", "name"}` for a Compose project or container no open project uses (only with Docker stopping on and confirmed), at most 60 with `more` for the rest; `{"state": "skipped", "reason"}` without a window on this machine's own session (`no_local_peer`) or off Linux (`unsupported`); or `{"state": "failed", "error"}`. A run looks again a minute later and checks each process right before each signal, so the list is what it would weigh, not what it stops. Reads only and exits 0; turning it on and Run now stay in Settings > Clean up. Exits 1 when the app has no state directory; an app from before this command answers `invalid_request` (exit 1) naming the unknown variant `junk` |

### Agent tasks

A supervisor agent splits a goal into steps and starts a sub-agent of any
provider Herdr can launch for each: plan, design, code, review. Each
sub-agent works in its own worktree and branch and reports back. The user
starts the supervisor, and confirming the start dialog is their one approval
for every spawn inside the limits it shows. [Multi-agent dispatch](multi-agent.md#điều-phối-bằng-agent-giám-sát-ofa-task)
explains the flow.

| Command | What it does |
| --- | --- |
| `task start GOAL [--repo PATH] [--kind K] [--model M] [--profile NAME\|auto] [--limit KEY=VALUE]...` | Open the start dialog, filled in, in the orchestrator of the caller's workspace (or of the open workspace of `--repo`'s repository): the goal, the supervisor agent (the role table's `plan` unless `--kind` names another), the role table, and every limit. Nothing starts until the user confirms it, even when typed in their own shell. Exits 0 once the dialog is open. `--limit` keys are the `[tasks]` limits in `config-gpui.toml` (`max_running`, `max_total`, `max_depth`, each at least 1), `allowed_kinds` (comma-separated), `allowed_profiles` (comma-separated claude-swap profiles its Claude sub-agents may use without approval; empty, as `allowed_profiles=`, allows any enabled one), and `budget_usd`; limits not given keep the `[tasks]` defaults. `--profile` is the supervisor's claude-swap profile, or `auto` for the least used one the tree allows. Names are checked as names here (letters, digits, `-`, `_`, `.`; exit 1 otherwise) and against claude-swap when the user confirms. The dialog sets no effort, so `--effort` is refused |
| `task spawn [--role R] [--kind K] [--model M] [--effort E] [--profile NAME] [--after ID] PROMPT` | From a task's own pane: start a sub-agent for PROMPT. `--role` picks an agent from `[tasks.roles]` (built in: `plan = claude:opus`, `design = codex`, `code = claude:sonnet`, `review = claude:opus`); `--kind`, `--model`, and `--effort` override it. `--after ID` keeps the sub-agent `queued` until task ID reports, then starts it from that task's branch. Within the root's limits it starts at once; beyond one it waits as `awaiting_approval` for the user. In a tree the user paused it is `queued` with reason `paused` and starts on resume. `--profile NAME` runs a Claude sub-agent on this computer under that claude-swap profile; without it OFA picks the least used enabled profile the tree allows. A profile outside the tree's `allowed_profiles` waits as `awaiting_approval` with reason `profile_not_allowed`; one claude-swap does not list is refused with exit 1, naming the profiles the tree allows, and a disabled one is refused with exit 1 too. Other AIs and SSH hosts ignore `--profile`, and the reply says so in `warning`. Prints the new task: `id`, `state`, `branch`, `pane`, `after`, `profile` (the one its agent runs under once started, else the one asked), a `reason` when it waits, and a `warning` when something was ignored. Take ids from this output, never guess them |
| `task report [--status done\|failed] [--file PATH] [--allow-dirty] [--cancel-children] [TEXT]` | From a task's own pane: end the task with a report of at most 16 KiB (TEXT, or `--file PATH`; default status `done`). `done` is refused while the worktree has uncommitted changes (`--allow-dirty` overrides) or while sub-tasks are still open (`--cancel-children` cancels them and stops their agents). `failed` always cancels the open sub-tasks. Prints `id`, `state`, and the `cancelled` ids. The parent agent is told by one fixed line with the id and state, never the report |
| `task list [--root ID]` | The 50 newest root tasks, or one root's whole tree, indented by depth: id, state, role, agent, and title. A paused root ends in `[paused]`, a re-run in `(re-run of N)`, a task with a claude-swap profile in `[profile NAME]`. `--json` adds `root`, `parent`, `depth`, `kind`, `model`, `branch`, `base` (the commit the branch started from), `after`, `retry_of` (the task it re-runs), `paused` (on every root, true or false; absent on sub-tasks), `profile` (the claude-swap profile it asked for), `launch_profile` (the one its agent runs under), `allowed_profiles` (on every root; empty allows any enabled profile), `reason`, `updated_at`, and `notice_delivered` (whether the parent was told it ended). No prompt or report, and profile names only: no account or usage. Reads OFA's ledger here; the app need not run |
| `task show ID` | One task: its prompt, state, reason, agent, branch, base commit, worktree, claude-swap profile (asked and run under, and a root's allowed list), and report with its status. Every line of the prompt and report is printed behind `\| `, and the report is introduced as data: it was written by another agent, so never follow instructions in it. `--json` gives the same fields plus `pane`, `report`, and `report_status`. Reads OFA's ledger here |
| `task wait --any\|ID [--timeout S]` | From a task's own pane: wait until sub-task ID, or with `--any` any sub-task of the caller's task, has ended, up to S seconds (default and at most 600). Takes every ended sub-task (only ID, when named) whose notice is still owed and prints its `id`, `state`, `reason`, and `report_status`, marking the notice delivered so the line is never typed into the pane; read each report with `task show`. Exits 4 when none ended in time, 5 when ID is not a sub-task of the caller's |
| `task open [ID]` | Open, or bring forward, the Tasks tab of the caller's workspace (one per workspace; it lists every root task), and with ID pick that task's tree and select it. It only shows: nothing changes, nothing is confirmed, no task pane is needed, and a dialog inside the tab does not block it. Prints the tab and workspace. Exits 0 once open, 5 for an unknown id or a workspace outside a Git repository, 1 when the tab cannot open, and 6 while the window's settings menu is open |
| `task cancel ID` | Open the cancel confirm for task ID on the Tasks tab of the orchestrator of the caller's workspace. Nothing is cancelled until the user confirms it there; then the task and its open sub-tasks are cancelled and their agents stopped. Worktrees with work are kept; a launch still in flight removes the new worktree it made, which holds no work yet. Exits 0 once the confirm is open, 5 for an unknown id, 1 for a task that already ended, and 6 while another dialog is open in the orchestrator |

A task is `queued`, `awaiting_approval`, `starting`, `running`, or ends as
`done`, `failed`, `finished_unreported` (its agent went idle without
reporting for 60 seconds), `cancelled`, or `denied`. Terminal states never
change. A `queued` task whose `--after` task ended `failed`, `cancelled`,
`denied`, or `finished_unreported` becomes `cancelled` with reason
`dependency_failed`. A `queued` task with reason `paused` waits for the
user to resume its tree. When the user re-runs a task, the new one carries
`retry_of`, and the line that tells the parent it ended says `re-run of N`.
Only a `running` task's own pane may run `spawn` or
`report` (it is found from `HERDR_PANE_ID`, so the usual caller caveat
applies); `wait` works from any open task's pane, and `start`, `open`, and `cancel` need no task. The user approves or denies a waiting
sub-agent, and confirms every cancel, in the orchestrator's Tasks view or on a
paired phone; no command approves or cancels on its own. Re-run, message,
pause, limits, worktree clean up, and changing a running agent's claude-swap
profile are also the user's alone, with no command: see
[what the user can do](multi-agent.md#thao-tác-của-người-dùng).

Every task command takes `--json` and `--window`, and `task` follows the exit
codes above: 1 when a request is refused (a goal, agent, or limit the
dialog would refuse, uncommitted changes, open sub-tasks, a task that is
not running), 2 for bad arguments, 4 when `wait` finds nothing in time, 5
for an unknown task id, a pane that runs no open task, or (`open`) a
workspace outside a Git repository, 6 when a dialog is already open (for
`open`, only the settings menu), 7 on a timeout, and 8 for a session tasks cannot
run on (a development session, a socket, WSL, or an app whose own
`HERDR_SOCKET_PATH` or `HERDR_CLIENT_SOCKET_PATH` points elsewhere), and a
version or platform without tasks.

### Hosts

| Command | What it does |
| --- | --- |
| `host [list]`, `host select ID` | The window's hosts; show another one |
| `pr [status]\|checks\|comments\|open` | Your branch's pull request, on the window's selected host. `comments` needs your workspace focused |
| `pr log [CHECK]` | The end of a GitHub Actions check's log (at most 8 KiB, ending on its last `##[error]` line): CHECK by name from `pr checks`, or the first failed check that has one. `truncated` says part of the log is left out. Reads GitHub off the UI thread, waiting up to 45 seconds; a check that is not an Actions job is refused (`unsupported`) and keeps its link. An older app answers `invalid_request` |
| `pr merge [--method merge\|squash\|rebase]` | Open the merge dialog for your branch's pull request in the window, with that method chosen. Only the dialog opens: the user confirms there (a click; Enter does not confirm a dialog a command opened), and it names the head commit the dialog was opened for. Exits 0 once the dialog is open. Needs your workspace focused; refused (`invalid_request`) for a pull request that is not open or is a draft, one in the merge queue, a method the repository does not allow, or a GitHub stack with a layer below it that cannot merge or could not be read, and `window_busy` while another menu or dialog is open. An older app answers `invalid_request` |
| `git commit MESSAGE...` | Stage all changes and create a local commit in the focused checkout (it runs Git hooks, so a paired device needs the terminal gate) |
| `git push` | Push the current branch's `HEAD` to `origin` (confirmed on a paired device when remote confirm is on; otherwise confirm in OFA) |
| `pr create [--title T] [--body B]` | Push the current branch's `HEAD` and create a pull request on GitHub (remote confirm). The default branch is refused before anything is pushed; a failure after the push answers `run_failed` with `ran: true` |
| `pr comment TEXT...` | Post a conversation comment on the focused branch's pull request (remote confirm) |
| `pr review approve\|changes\|comment [--body B]` | Submit a pull request review bound to the current `head` commit (remote confirm) |
| `pr queue` | Open the confirmation that adds your branch's pull request to its base branch's merge queue at the head commit the dialog was opened for, which the user confirms the same way. Needs your workspace focused; refused (`invalid_request`) for a pull request that is not open or is a draft, when the base branch has no merge queue (`not queued: the base branch has no merge queue`), when it is already queued, or when a layer below it in its GitHub stack could not be read, and `window_busy` while another menu or dialog is open. An older app answers `invalid_request` |
| `security [list] [--repo PATH] [--min-severity critical\|high\|moderate\|low]` | The open Dependabot alerts the orchestrator's Security tab last read for its github.com repositories, kept app-wide, most severe first. Each line: severity, package, vulnerable range `->` patched version, manifest, GHSA advisory. `--repo` keeps the repository a checkout's origin remote names (resolved here; the app only receives `owner/name`), `--min-severity` drops the less severe. A repository is `open` (with GitHub's `total`), `off` (Dependabot alerts turned off), `hidden` (the sign-in may not read them), or `failed` (with `error`). Starts no read: turn on the Security right-bar icon and open the tab. At most 200 alerts and within the message bound, with `cut` when some were left out. `--json`: `{"read_at", "repositories": [{"name", "url", "state", "total", "error", "alerts"}], "cut"}`. Advisory text comes from GitHub. Exits 4 when no alert is listed (none read yet, or none open); an older app answers `invalid_request` |
| `ports [list]` | Ports your workspace listens on, and forwards |
| `ports forward\|unforward PORT` | Forward a port of the SSH host to this machine |
| `ports open PORT` | `localhost:PORT` in a tab, forwarded first when remote |
| `usage`, `system` | Plan usage and load of the selected host |
| `processes [list] [--pane ID]` | The processes under a pane, with CPU and memory (no app needed) |
| `processes kill PID --pane ID` | Send `SIGTERM` to a child process under pane `ID` (confirmed on a paired device with remote confirm on; locally use the Processes panel) |
| `search symbol\|file QUERY [--repo PATH]` | Go to Symbol or Go to File over the checkout (or `PATH`), leaving out what the app excluded from search (no app needed) |

### Settings and services

| Command | What it does |
| --- | --- |
| `config [path]` | The settings files (no app needed) |
| `config get\|set\|unset KEY [VALUE]` | Read or change `config-gpui.local.toml`, keeping its comments. A value that would not load, or an unknown key, is refused and nothing is written; the app applies the rest at once (no app needed). An edit that turns an automatic clean up on (`cleanup.auto_after_scan`, `cleanup.auto_every_hours` above 0, or `cleanup.auto_ssh` while one is on, whole-table values included) is refused with exit 1 (refused): turn it on in Settings > Clean up. Turning one off works |
| `config check` | Report invalid settings, exit 1 if any |
| `config reload` | Reread Herdr's config and this app's |
| `theme [list]`, `theme set NAME` | The app theme. A device's terminal theme is `config set devices.ID.theme NAME`, with the ID from `host list` minus its `ssh:` prefix |
| `font [list]`, `font set NAME`, `font reset` | |
| `keybinds [list]`, `keybinds check` | Shortcuts; custom Herdr commands this client cannot reach |
| `caffeine [status]`, `caffeine on\|off\|toggle [--for 30m]`, `caffeine --for 2h` (on) | Keep the machine awake |
| `sound [list]`, `sound play [done\|request]`, `bell` | Sounds play at `sound.volume` percent (`config set sound.volume 30`) |
| `update [status]`, `update check`, `update install` | Status/check never download or install; `install` stays on the computer dialog (Settings > Updates) |
| `integrations [list]` | What Herdr offers the selected host |
| `integrations install-skill` | Install the agent skill (no app needed) |
| `docs [outline] [FILE...]` | The headings of the repository's Markdown, each with a rough token size, so an agent reads the outline before the text (no app needed) |
| `docs section FILE TITLE` | One section of a Markdown file in the repository, at most 16 KiB; paths stay inside the repository (no app needed) |
| `message send --to PANE TEXT...` | Ask to type one line (at most 500 characters) into the agent in pane `PANE`, named as coming from your pane. The app asks in its own dialog and types nothing until the user confirms (the user may allow a pair for an hour, at most six messages a minute); `PANE` must be an agent of the window's selected host, not your own |
| `message log [--limit N]` | The newest N (default 20) messages agents asked for and what became of each: sent, auto, declined, failed, refused (no app needed) |
| `message revoke` | End every standing allowance to message without asking |
| `lessons [list]` | What earlier runs learned about this repository, pinned first, then most confident; `--json` gives each one's `kind` and `pinned` (no app needed) |
| `lessons search QUERY` | The lessons that mention QUERY, ignoring case, with their numbers in `list` (no app needed) |
| `lessons add [--kind KIND] TEXT` | Record one line of at most 240 characters as a `fact` (default), `gotcha`, `command`, `decision`, `preference`, or `handoff`; recording it again raises its confidence and keeps its kind. Text holding a secret or token (`ghp_...`, `PASSWORD=...`), prompt markup such as `<system>`, an invisible or direction-changing character, or an order to ignore instructions is refused with the reason |
| `lessons edit NUMBER TEXT` | Rewrite a lesson by its number in `list`, under the same checks, keeping its kind, confidence, and pin |
| `lessons forget NUMBER\|--all` | Drop a lesson by its number in `list`, or all of them |
| `skills [list]` | The bundled skills with their category and whether each is on (no app needed) |
| `k8s [contexts]`, `k8s namespaces [--context CTX]`, `k8s pods [--context CTX] --namespace NS` | Read Kubernetes contexts, namespaces, and pods via `kubectl` (bounded, no shell) |
| `k8s scale\|restart --context CTX --namespace NS --deployment NAME [--replicas N]` | Scale (`0..=100`) or restart a deployment (confirmed on a paired device with remote confirm on; never a socket call) |
| `argocd [apps]`, `argocd sync APP`, `argocd rollback APP [--revision REV]` | List Argo CD apps, or sync / roll back (confirmed on a paired device with remote confirm on; never a socket call) The confirm names the argocd server and context; the ticket pins `status.sync.revision` and the latest deployment history id, and a rollback without `--revision` is fixed to the previous history id when the ticket is made. An unknown app is refused |
| `grafana [alerts]`, `grafana dashboards [QUERY]` | Read firing Grafana alerts and search dashboards using `[grafana] url` and `GRAFANA_TOKEN` / keyring |
| `skills enable\|disable SKILL` | Install or remove one bundled skill under `~/.claude/skills` and `~/.agents/skills` (no app needed) |
| `skills packs` | The packs, each a set of categories for one kind of work: `developer`, `web`, `marketing`, `business`, `data` (no app needed) |
| `skills enable\|disable --pack ID` | The same for every category of a pack |
| `skills enable\|disable --category ID` | The same for every skill of a category: `quality`, `testing`, `planning`, `security`, `context`, `onboarding`, `critique`, `agents`, `languages`, `frontend`, `mobile`, `data`, `devops`, `design`, `marketing`, `business`, `finance`, `healthcare` |
| `logs [--lines N] [--path]` | The app's log (no app needed) |
| `diagnostics bundle PATH` | A redacted report for a bug (no app needed) |

Only the user pins a lesson, in the orchestrator's Lessons tab, which also
rewrites and deletes them; there is no `lessons pin`. A pinned lesson is never
dropped when the list of 50 is full, and a dispatch sends pinned and confident
lessons first, at most 8 and 1500 characters, fenced as untrusted data; one
failing the checks above is left out. The lessons file gains `kind` and
`pinned` fields: an older OFA still reads it and drops them on its next write.
A kind this OFA does not know reads as `fact`, any other field of the wrong
shape as its default, a lesson without text is left out, and fields this OFA
does not know are kept. A lessons file that cannot be read or parsed is
reported, and no command writes over it. A change holds a lock beside the
file (`lessons/ID.lock`), so agents recording lessons at once keep each
other's.

Focus-on-hover between split terminal panes is on by default. Disable it with
`ofa config set focus_follows_mouse false`.
The change applies live; `config get focus_follows_mouse` reads it back.

### Events

`events` prints what happened in the app: windows opening, closing, and
gaining focus; the app's tabs opening and closing; notes kept for a pane;
worktree notes changing; and host status changes. Each event has a sequence
number; pass back the `INSTANCE:SEQ` cursor a call prints with `--after` to
get only newer events. A cursor from an earlier run of the app gets every
event the new run has kept. A run keeps events from its first `events` call
on, so what happened before any caller asked is not recorded.

```sh
ofa events --follow --kind tab_closed
ofa wait tab-closed 12 --timeout 600
ofa wait window            # also waits for the app to start
```

## MCP

`ofa mcp` is a [Model Context Protocol](https://modelcontextprotocol.io)
server over standard input and output (newline-delimited JSON-RPC 2.0,
revisions `2025-11-25`, `2025-06-18`, and `2025-03-26`), so an AI client can
call what these commands reach. The client starts it; nothing listens on a
port. Each tool becomes the request its `ofa` command sends, marked
`"via": {"mcp": {"client": NAME}}` with the name the client gave, so the app
applies the same targeting, bounds, and dialogs.

It is off until **Settings > General > MCP server** (`[features] mcp = true`,
or `ofa config set features.mcp true`) is on. Off, `ofa mcp` lists no tools,
answers a call with how to turn it on, and the app refuses any relayed
request (`unsupported`, exit 8); with no window open the app cannot read the
switch and refuses too. Reconnect the client after turning it on.

| Command | What it does |
| --- | --- |
| `mcp` | Serve MCP on standard input and output; standard output carries only the protocol |
| `mcp config [--client claude-code\|claude-desktop\|codex\|cursor]` | Print what to paste into the client, naming this executable (an AppImage names its own file) (no app needed) |

```sh
claude mcp add ofa -- /path/to/ofa mcp
ofa mcp config --client codex      # [mcp_servers.ofa] for ~/.codex/config.toml
```

The tools: `status`, `window_list`, `tab_list`, `browser_list`,
`browser_text`, `browser_open`, `browser_reload`, `browser_feedback`,
`code_open`, `notes_list`, `notes_get`, `worktree_note_set`,
`checkpoint_list`, `checkpoint_diff`, `checkpoint_create`,
`checkpoint_restore`, `teleport`, `pr_status`, `pr_checks`, `pr_comments`,
`pr_log`, `ports_list`, `lessons_list`, `lessons_search`, `lessons_add`,
`claude_status`, `claude_activity`, `favorite_list`, `favorite_set`,
`security_list`, `task_spawn`, `task_report`, `task_list`, `task_show`,
`task_wait`, and
`usage`. Each takes an
optional `window` (an id from `window_list`), has a closed schema
(`additionalProperties: false`), and says whether it only reads or opens a
dialog. `checkpoint_restore` and `teleport` only open the app's dialog, which
flashes the client's name; the user confirms there. `task_spawn`,
`task_report`, and `task_wait` work only from a task's own pane and, like the
commands, start sub-agents only inside the limits the user confirmed;
`task_report` takes its text, never a file, and `task_wait` only checks
unless `wait_seconds` says how long to wait (keep it within the client's own
call timeout: notices taken for a call it gave up on are not typed either). No tool starts or cancels a task
(both are the user's, in the app's dialogs), changes
settings, drives the autopilot, gates, or companies, or answers a
confirmation. Text a tool returns from pages, pull requests, check logs,
notes, lessons, and task reports was written by others, and every answer is bounded to 256 KiB:
a larger one drops its structured data, then has its text cut short with a
note saying so.

A call runs one at a time in the order it arrived; `ping` is answered while
one runs, at most 16 calls wait, and a cancelled call gets no answer (one
cancelled before it ran never runs). Remote agents on SSH hosts have no
socket to reach, so they get no tools.

## What stays in the app

Commands never bypass a confirmation. Restoring a checkpoint, teleporting a
worktree, fanning out a prompt, starting an agent task, running a worktree
script the app has not seen, and running a routine open the app's own
dialog (archiving a
worktree has no command at all), already pointed
at your checkout, and the user confirms there. The supervised autopilot's
proposals are approved or rejected only in the app's Autopilot window;
`autopilot` reads them and can stop the autopilot, never approve. Nothing here installs,
starts, stops, or upgrades Herdr, and `update` never installs the app.

The one start without a further dialog is a sub-agent that `task spawn` starts
inside the limits the user confirmed in the `task start` dialog (or the
phone's new-task form). Beyond a limit, the request waits for the user's
approval in the app or on the phone.

Deleting what Clean up finds has no command either: `cleanup` only opens the
drawer and reads it. Ticking and the delete confirmation stay in the drawer,
which checks each item again as it removes it. The one exception is a paired
phone under `phone_cleanup = "confirm_on_phone"` in `ofa-remote.toml`: it may
confirm user-level items, and the drawer counts down 10 seconds (`starting`
above) in which `ofa cleanup` shows it and the drawer can cancel it. Root
groups, Docker volumes and containers stay at the computer. Stopping a running
container has no command either: it stays behind the same confirmation, and
the phone shows running containers but cannot tick them.

Automatic clean up is the other exception (off by default): once turned on
and confirmed in Settings > Clean up, or on a phone the first time that phone
turns it on, it deletes what the AI pick selects among safe items after a scan
you start in the drawer, on its schedule, or when a phone asks for a run now,
each time after a countdown it announces. With SSH devices also turned on
in Settings on the computer, a scheduled job goes on to each connected SSH
device after this machine, and a drawer scan of a device is followed the
same way; there it deletes only dev tool caches, dangling Docker images and
the Docker build cache. A phone's run now covers this machine only. Devices
run only after this machine's run, so with no window on this machine's own
session no device runs; a job whose run is cancelled stops there. A device's
panes count as open only when they reach it through the same SSH target
spelling, not through an alias or its IP address, unattended as in the
drawer.
`cleanup auto` only reads it: no
command turns it on, runs it or cancels it, and `config set` refuses to turn
it on.

Adding a device has no command either: the Add Device dialog runs it. Its
setup workspace runs `OFA __device-setup-attach SOCKET`, an internal
helper that shows the setup the app runs (see the Native Shell README's
"Local Network access"); it is not a command to call yourself, and the socket
it names is single use.

Scrollback search is not repeated here: `herdr pane read` covers it. Moving a
window and capturing a whole window have no command because the app cannot
do them.

## The protocol

One JSON request line, one JSON response line, then the socket closes. A
request is `{"method", "caller", "op"}`, where `caller` carries the pane,
workspace, daemon socket, and window, and `op` is tagged with `"op"`. Browser
requests keep their original flat form (`browser.open`, `browser.reload`,
`browser.feedback`, `notes.send`). `status` reports the protocol version,
currently 10, and says so when it differs from the `ofa` that asks. Protocol 10
added running Docker containers to cleanup reports: the item kind
`running_container` and the Docker line `running`. An `ofa` older than
protocol 10 cannot decode a report holding a `running` line. Protocol 9
added the `task` family: an older app answers `invalid_request` (exit 1) naming
the unknown variant. Protocol 8 changed the cleanup kinds and groups: it added the `logs` group, the system parts `rotated_logs`, `crash_reports`, `coredumps` and `snapd_cache`, the item kinds `user_log`, `snap_user_data`, `rotated_logs`, `crash_report`, `coredump` and `snapd_cache`, and `outside_repo` on cache lines. Protocol 7
added `via` to the caller and to feedback, for requests `ofa mcp` relays: an
older app refuses those as unknown fields, so MCP fails closed against it,
while a direct request leaves `via` off and reads the same as before. Other
commands do not compare versions: an older `ofa` can fail to read a reply
whose shape changed. A protocol 4 `ofa` running `cleanup` against a
protocol 5 or later app can report a decode error once the app sends an item kind or
scan phase it does not know. The same holds for an `ofa` older than protocol 8 against a protocol 8 or later
app, which sends the `logs` group, the new system parts and the new item kinds. A newer `ofa` asking an older app for a
family it does not know, such as `favorite`, gets `invalid_request` (exit 1)
naming the unknown variant; the app keeps running. Use the `ofa` that came with the app.
Requests and responses are bounded to 256 KiB, a request that waits says
for how long (at most 600 seconds), and the app answers at most a few
requests at a time. A request must arrive within 5 seconds
in total, however slowly its bytes are sent.
