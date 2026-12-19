# Command line

`ofa` is also a command line for the running OFA. Herdr's own
`herdr` CLI drives the daemon: workspaces, terminal tabs, panes, agents,
worktrees, and notifications. `ofa COMMAND` covers what only this
client knows or draws: its windows, its own tabs (pages, code, reviews, the
orchestrator, Devices), worktree notes, checkpoints, forwarded ports, and its
settings.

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
| `app focus\|hide\|quit` | Bring the app forward, hide it, or quit it (Herdr keeps running) |
| `window [list]` | Windows with their IDs, size, workspace, and hosts |
| `window new [--session NAME]` | Another window, of your own Herdr session or a named local session |
| `window focus ID` | Bring a window forward |
| `window fullscreen [on\|off\|toggle]` | |
| `window size [WIDTHxHEIGHT]` | Print or set the window's size; windows cannot be moved |
| `window detach\|reconnect` | Detach from, or reconnect to, the selected host |
| `ui sidebar\|statusbar [on\|off\|toggle]` | For this window and session |
| `ui font-size +\|-\|reset\|POINTS` | The terminal font size for this session |
| `run COMMAND` | An app command by its `[keybindings]` name, as the palette runs it. Run from inside Herdr (an agent's pane), commands that would go straight to the daemon against the window's focused pane, tab or workspace (clear, close, split, new tab, and the like) are refused, since that focus may not be the caller's: use the `herdr` CLI for your own pane |
| `commands` | The names `run` accepts (no app needed) |

### The app's own tabs

| Command | What it does |
| --- | --- |
| `tab [list]` | Pages, code, reviews, the orchestrator, and Devices tabs with IDs |
| `tab focus\|close ID` | |
| `browser open\|reload\|feedback` | See [browser tabs](../crates/ofa/README.md#browser-tabs) |
| `browser list` | Page tabs only |
| `browser navigate ID URL` | Load another address in a page tab |
| `browser back\|forward ID` | |
| `browser text ID` | The page's visible text |
| `browser screenshot ID PATH` | A PNG of the visible page, at most 2000 px a side (macOS) |
| `code open FILE[:LINE]` | A code tab at a line, where the file can be edited and saved |
| `code edit FILE[:LINE]` | Your terminal editor, in a new pane beside yours |
| `devices` | The Devices overview |
| `orchestrator [--repo PATH]` | The orchestrator of your checkout, or of PATH |
| `orchestrator items\|issues\|prs` | What it last synced, from its local database (no app needed) |
| `retry RUN [--repo PATH]` | Open the dispatch dialog again for the issue of an ended run, in the orchestrator of the window that lists it. The extra instructions start with what the run's failed gates found (OFA's ledger keeps the first three findings of each failed round), and the branch name is one no other branch has. The app dispatches nothing until the user confirms the dialog |
| `digest [--company SLUG] [--since YYYY-MM-DD]` | What happened for the chosen company (or SLUG) from local midnight today or the date: estimated spend of each member, the runs' timeline entries counted by kind, and the proposals waiting for you (no app needed) |
| `timeline RUN [--repo PATH] [--after SEQ] [--limit N] [--find TEXT]` | What OFA recorded for an agent run: dispatch, prompts, checkpoints, review notes, merge, stop. The newest entries, or those after SEQ; `next` in `--json` continues; `--find` keeps, of those, the entries whose kind, actor, or details hold TEXT. Exits 4 when there are none (no app needed) |
| `cost [--run ID] [--repo PATH] [--since YYYY-MM-DD]` | Estimated agent spend from Claude Code and Codex transcripts, on this machine and on the SSH hosts runs were dispatched to: the total, each model, and each run with its host (`local` or the SSH destination; matched by its worktree, the rest unattributed, per repository and host). List-price estimates; override prices in `pricing.toml` beside `config-gpui.toml`. Exits 4 when nothing was recorded (no app needed) |
| `review [--against REV \| --commit REV]` | The review of your workspace's changes: uncommitted, or as it was last shown; `--against` compares the working tree with a branch, tag, or commit, uncommitted work included; `--commit` shows one commit's own changes against its parent. REV is a name or expression such as `HEAD~3`, never an option, range, or path |
| `review verdict approve\|changes\|ready --run ID [--repo PATH] [--note TEXT]` | Record a verdict on a run in OFA's ledger, moving its review state (`ready` hands it to review). From a Herdr pane in a run's worktree you act as that run's company member, whose role needs `review`; a run's own agent may only mark it ready. The company's policy decides, and a refusal is recorded in the run's timeline and exits 1 (no app needed) |
| `gate status --run ID [--repo PATH]` | Where each quality gate of a run stands (end-to-end tests and code review): pending, running, fixing, passed, failed with its round and findings, or error, as OFA's ledger recorded it. Exits 4 when no gate has run on it (no app needed) |
| `gate run checks\|e2e\|review --run ID` | Start one gate on a run an orchestrator of the window lists, as its Run gates button does: the repository's check command, `npx e2e` or `ocr` runs in the run's worktree, and a failure sends the run's agent a fix task, up to the company's `max_rounds`. The company's policy decides each step, and one its matrix sets to `confirm` waits for you in the app. Runs on this machine only; a run on another host is refused as not supported yet |
| `guard [status] [--repo PATH]` | Where the optional pre-push guard stands in each linked worktree of PATH's repository (default: the current directory's): `installed`, `absent`, `foreign` (a `core.hooksPath` you set, which OFA never replaces), or `error`, whether the run's company turns it on (`[guard] pre_push`), and the OFA run working there. Exits 4 when there is no linked worktree (no app needed) |
| `guard check-push --config PATH` | What the managed pre-push hook runs, with Git's ref lines on standard input: refuses a push to a protected branch unless the run's member has a role with `push = "any"` (a role with `push = "none"` pushes nothing), records the refusal in the run's timeline, and exits 1. A hook is advisory, since `git push --no-verify` skips it: keep GitHub branch protection on (no app needed) |
| `budget [status]` | The chosen company's estimated spend in its budget period against its soft and hard budgets; past the hard budget agents may not start new work. Exits 4 when the company sets no budget (no app needed) |

### Worktrees and agents

| Command | What it does |
| --- | --- |
| `notes [list]` | Every worktree note |
| `notes get\|clear`, `notes set TEXT` | The note on your checkout (its repository and branch) |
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
| `remote [status]` | Whether remote control from a phone is on, where OFA listens, whether a phone may approve, and how many phones are paired (no app needed; never prints a code or token) |
| `notebook [list] [--kind K] [--find TEXT] [--all]`, `notebook show ID` | The notes, prompts for an AI, and tasks kept as Markdown files in the `notebook` folder beside the config; pinned first, then the newest. Done tasks are left out unless `--all`. Exits 4 when none match (no app needed) |
| `notebook add [--kind K] [--title T] [TEXT]`, `notebook done\|reopen\|pin\|unpin\|rm ID`, `notebook path [ID]` | Add a note (text from the arguments, else standard input), finish or reopen a task, pin, delete, or print the folder or a note's file. The Notes tab of the orchestrator shows the same folder |
| `discord [status]` | Whether the Discord link is on, whether a bot token is saved, and how many users may give orders (no app needed) |
| `discord token` | Save the bot token read from standard input in the system keyring; never printed. `discord forget` removes it |
| `discord enable`, `disable` | Turn the link on or off in `ofa-discord.toml`; OFA reads it when it starts |
| `discord allow USER_ID`, `disallow USER_ID` | Who may type into an agent from Discord. With nobody allowed the bot obeys no one |
| `discord link CHANNEL_ID`, `unlink` | From an agent's pane: link its tab to a channel, so allowed users' messages there are typed into the agent and its status changes are posted back. Asks in the app first; the link exists once you confirm. Lasts until OFA quits |
| `remote open` | Open the app's remote-control window, where a phone is paired with a code only that window shows, and removed |
| `db [list]` | The saved database connections in `databases.toml` beside the config: name, kind, and where each points (no app needed; never prints a password) |
| `db open NAME` | Open the connection's own client (`psql`, `mysql`, `sqlite3`, `redis-cli`) in a new tab of your window, with its saved password from the system keyring. Connections and their SQL files are managed in the Databases panel |
| `db test NAME` | Whether the database answers, asked by its client on this machine with the saved password; prints how long it took, or the client's error |
| `autopilot [status]` | The chosen company's autopilot mode (`off`, `supervised`, or `auto`), how many proposals wait for approval, and its last plan (no app needed) |
| `autopilot queue` | The proposals waiting for approval, each with its reason, member, persona, repository, and issue (no app needed; exits 4 with none) |
| `autopilot stop` | Emergency stop: the running app turns every company's autopilot off at once and clears the waiting proposals |
| `claude [status] [--pane ID]` | The Claude Code session of a pane (default `HERDR_PANE_ID`): model, context used and free, the autocompact buffer, an estimated split (system prompt and tools, memory files, skills, messages; one total when the session was resumed or compacted), the config profile (`unknown` when profiles share a projects folder), memory file and skill counts, and configured MCP connectors (name, scope, transport; never env or headers) with notes for unreadable config. Estimates are marked `≈`, a window inferred from usage `≥`; `--json` marks the split `estimated`. Read once on a background thread, within 10 seconds; needs the window to show this machine's own session. Exits 5 when the pane runs no Claude session or has no reply yet (or the window shows another session), 1 for a bad pane ID (an invalid request, as in other families) or a window of another computer, 7 when the read times out |
| `claude activity [--pane ID]` | What the pane's Claude Code session does beside its conversation, read from the last 1 MiB of its transcript and the ends of its newest sub-agent transcripts: the plan of its latest `TodoWrite` (steps with status), its sub-agents (`Agent` calls) and background shells (`Bash` with `run_in_background`), running first, each with its label, how long it ran and whether it is running, done, failed or stopped, and the files its `Edit`, `MultiEdit`, `Write` and `NotebookEdit` calls changed, its sub-agents' included (newest first, at most 50). Lists hold at most 50 items, labels 120 characters. `--json` returns the arrays with a `counts` object. Same window, timeout and exit codes as `claude status`, except that a session with no reply yet still answers |
| `claude open` | Open the Claude session drawer; an open one is left as it is, and it closes the Clean up drawer (refused with exit 6 while Clean up runs a command as the administrator). Needs the window to show this machine's own session |
| `favorite on\|off [--pane ID]` | Star the agent in a pane (default `HERDR_PANE_ID`), so the agents panel and the phone list it first under Favorites, or unstar it. `on` needs an agent running in the pane on the host the window shows; `off` also takes a starred pane whose agent has exited. `--json` prints `{"pane", "favorite"}`. Exits 5 when no agent runs there or the window shows another session, 1 for a bad pane ID |
| `favorite [status]` | The panes starred on the window's host, the oldest first (`--json`: `{"panes": [...]}`). A host's favorites are dropped when its Herdr restarts, as pane IDs start over |
| `cleanup open` | Open the Clean up drawer in the window, which scans this machine for merged worktrees, build caches, and Docker leftovers. Returns at once; an open drawer is left as it is, since closing it would cancel a scan or removal that runs. The window must show this machine's own session, else exit 1; a new drawer whose scan cannot start, as while another window scans, also exits 1 |
| `cleanup [status] [--wait S]` | What the drawer holds, without starting or opening anything: `closed`, `scanning` (with its phase), `removing` (with `command`, the line of the program it runs, while one runs), `starting` (a clean up a paired phone confirmed, with the phone's `device` name and `starts_in` seconds left before it runs, while it can still be cancelled in the drawer; an older app never sends it), `failed` (with a `reason` key), or `report`. A report lists each group (worktrees with why each is kept, build caches, Docker as `local`, `remote`, `not_installed` or `not_responding`, and `home` and `system`, which the text leaves out while they are empty) with at most 50 lines (25 for `home` and `system`), the group's `count`, `total` (`at_least` when a size is a lower bound, `up_to` when one is an upper bound, such as the journal's or a hard-linked home entry's; the text prints that as `up to`), `incomplete`, and `truncated`. After a removal the report also has `last_removal`: `freed` (`bytes` and `exact`), `at_least` and `up_to` (each present only when true: a lower bound, an upper bound, and both together an estimate either way; an older app sends neither, and its inexact `freed` is a lower bound), `skipped` (items left alone because they changed) and `pending` (worktrees Herdr has not yet removed), and, from this version, `report`: `freed` (one `{"group", "size"}` per group that freed anything), `skipped` (at most 20 `{"name", "reason"}` items not removed, worktrees Herdr still has to remove included, with `more_skipped` counting the rest), and `space` (each disk's `mount` with its free bytes `before` the scan and `after` the run, empty until both are read). A `group` is one of `worktrees`, `caches`, `docker`, `dev_caches`, `app_caches`, `temp_files`, `ide_caches`, or a system part: `apt_cache`, `packages`, `snaps`, `journal`. The text prints it as `Last removal freed SIZE; N left alone, M still waiting for Herdr`, with `≥`, `up to` or `≈` before an inexact size. `system_notes` lists each system group that offers nothing and why: `{"status": "not_linux", "part"}`, `{"status": "missing_program", "part", "program"}` (the absolute path that is missing), or `{"status": "failed", "part", "detail"}` (its preview's error), with `part` one of `apt_cache`, `packages`, `snaps`, or `journal`; the text prints them under `System groups not offered here:`, one `  GROUP: REASON` line each. The journal's size is only an upper bound, since vacuuming removes archived files only. Exits 0 with a report, even one with nothing to clean (`nothing_to_clean`), 4 while there is none (no drawer, scanning, starting, removing, or `--wait` ran out), 1 when the scan failed or the window shows another machine's session, 5 when it shows another session of this machine. `--wait` waits up to S seconds (at most 600) for a scan or removal to finish; with no drawer open it also waits for the user to open one. Docker is `local` only through the system socket, the rootless one in `$XDG_RUNTIME_DIR`, or a named pipe; any other socket, Docker Desktop's under `~/.docker` included, may be forwarded from another machine and is `remote`. Each image is checked for tags just before it is removed, but one tagged in that moment is still removed: Docker has no removal that refuses it |

### Hosts

| Command | What it does |
| --- | --- |
| `host [list]`, `host select ID` | The window's hosts; show another one |
| `pr [status]\|checks\|comments\|open` | Your branch's pull request, on the window's selected host. `comments` needs your workspace focused |
| `pr log [CHECK]` | The end of a GitHub Actions check's log (at most 8 KiB, ending on its last `##[error]` line): CHECK by name from `pr checks`, or the first failed check that has one. `truncated` says part of the log is left out. Reads GitHub off the UI thread, waiting up to 45 seconds; a check that is not an Actions job is refused (`unsupported`) and keeps its link. An older app answers `invalid_request` |
| `pr merge [--method merge\|squash\|rebase]` | Open the merge dialog for your branch's pull request in the window, with that method chosen. Only the dialog opens: the user confirms there (a click; Enter does not confirm a dialog a command opened), and it names the head commit the dialog was opened for. Exits 0 once the dialog is open. Needs your workspace focused; refused (`invalid_request`) for a pull request that is not open or is a draft, one in the merge queue, a method the repository does not allow, or a GitHub stack with a layer below it that cannot merge or could not be read, and `window_busy` while another menu or dialog is open. An older app answers `invalid_request` |
| `pr queue` | Open the confirmation that adds your branch's pull request to its base branch's merge queue at the head commit the dialog was opened for, which the user confirms the same way. Needs your workspace focused; refused (`invalid_request`) for a pull request that is not open or is a draft, when the base branch has no merge queue (`not queued: the base branch has no merge queue`), when it is already queued, or when a layer below it in its GitHub stack could not be read, and `window_busy` while another menu or dialog is open. An older app answers `invalid_request` |
| `security [list] [--repo PATH] [--min-severity critical\|high\|moderate\|low]` | The open Dependabot alerts the orchestrator's Security tab last read for its github.com repositories, kept app-wide, most severe first. Each line: severity, package, vulnerable range `->` patched version, manifest, GHSA advisory. `--repo` keeps the repository a checkout's origin remote names (resolved here; the app only receives `owner/name`), `--min-severity` drops the less severe. A repository is `open` (with GitHub's `total`), `off` (Dependabot alerts turned off), `hidden` (the sign-in may not read them), or `failed` (with `error`). Starts no read: turn on the Security right-bar icon and open the tab. At most 200 alerts and within the message bound, with `cut` when some were left out. `--json`: `{"read_at", "repositories": [{"name", "url", "state", "total", "error", "alerts"}], "cut"}`. Advisory text comes from GitHub. Exits 4 when no alert is listed (none read yet, or none open); an older app answers `invalid_request` |
| `ports [list]` | Ports your workspace listens on, and forwards |
| `ports forward\|unforward PORT` | Forward a port of the SSH host to this machine |
| `ports open PORT` | `localhost:PORT` in a tab, forwarded first when remote |
| `usage`, `system` | Plan usage and load of the selected host |
| `processes [--pane ID]` | The processes under a pane, with CPU and memory (no app needed) |
| `search symbol\|file QUERY` | Go to Symbol or Go to File over the current checkout, leaving out what the app excluded from search (no app needed) |

### Settings and services

| Command | What it does |
| --- | --- |
| `config [path]` | The settings files (no app needed) |
| `config get\|set\|unset KEY [VALUE]` | Read or change `config-gpui.local.toml`, keeping its comments. A value that would not load, or an unknown key, is refused and nothing is written; the app applies the rest at once (no app needed) |
| `config check` | Report invalid settings, exit 1 if any |
| `config reload` | Reread Herdr's config and this app's |
| `theme [list]`, `theme set NAME` | The app theme. A device's terminal theme is `config set devices.ID.theme NAME`, with the ID from `host list` minus its `ssh:` prefix |
| `font [list]`, `font set NAME`, `font reset` | |
| `keybinds [list]`, `keybinds check` | Shortcuts; custom Herdr commands this client cannot reach |
| `caffeine [status]`, `caffeine on\|off\|toggle [--for 30m]`, `caffeine --for 2h` (on) | Keep the machine awake |
| `sound [list]`, `sound play [done\|request]`, `bell` | Sounds play at `sound.volume` percent (`config set sound.volume 30`) |
| `update [status]`, `update check` | Never downloads or installs |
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
event the new run has kept, so a restart never hides events.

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
`security_list`, and
`usage`. Each takes an
optional `window` (an id from `window_list`), has a closed schema
(`additionalProperties: false`), and says whether it only reads or opens a
dialog. `checkpoint_restore` and `teleport` only open the app's dialog, which
flashes the client's name; the user confirms there. No tool changes
settings, drives the autopilot, gates, or companies, or answers a
confirmation. Text a tool returns from pages, pull requests, check logs,
notes, and lessons was written by others, and every answer is bounded to 256 KiB:
a larger one drops its structured data, then has its text cut short with a
note saying so.

A call runs one at a time in the order it arrived; `ping` is answered while
one runs, at most 16 calls wait, and a cancelled call gets no answer (one
cancelled before it ran never runs). Remote agents on SSH hosts have no
socket to reach, so they get no tools.

## What stays in the app

Commands never bypass a confirmation. Restoring a checkpoint, teleporting a
worktree, fanning out a prompt, running a worktree script the app has not
seen, and running a routine open the app's own
dialog (archiving a
worktree has no command at all), already pointed
at your checkout, and the user confirms there. The supervised autopilot's
proposals are approved or rejected only in the app's Autopilot window;
`autopilot` reads them and can stop the autopilot, never approve. Nothing here installs,
starts, stops, or upgrades Herdr, and `update` never installs the app.

Deleting what Clean up finds has no command either: `cleanup` only opens the
drawer and reads it. Ticking and the delete confirmation stay in the drawer,
which checks each item again as it removes it. The one exception is a paired
phone under `phone_cleanup = "confirm_on_phone"` in `ofa-remote.toml`: it may
confirm user-level items, and the drawer counts down 10 seconds (`starting`
above) in which `ofa cleanup` shows it and the drawer can cancel it. Root
groups, Docker volumes and containers stay at the computer.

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
currently 7, and says so when it differs from the `ofa` that asks. Protocol 7
added `via` to the caller and to feedback, for requests `ofa mcp` relays: an
older app refuses those as unknown fields, so MCP fails closed against it,
while a direct request leaves `via` off and reads the same as before. Other
commands do not compare versions: an older `ofa` can fail to read a reply
whose shape changed. A protocol 4 `ofa` running `cleanup` against a
protocol 5 or later app can report a decode error once the app sends an item kind or
scan phase it does not know. A newer `ofa` asking an older app for a
family it does not know, such as `favorite`, gets `invalid_request` (exit 1)
naming the unknown variant; the app keeps running. Use the `ofa` that came with the app.
Requests and responses are bounded to 256 KiB, a request that waits says
for how long (at most 600 seconds), and the app answers at most a few
requests at a time. A request must arrive within 5 seconds
in total, however slowly its bytes are sent.
