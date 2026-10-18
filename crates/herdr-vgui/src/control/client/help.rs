//! Usage text for every control command.
use crate::cli::control::FAMILIES;

const COMMON: &str = "\
Every command accepts --json, printing one JSON document, and --window ID,
acting in that window (IDs come from `window list`). By default a command
acts in the window showing the caller's workspace (HERDR_WORKSPACE_ID), and
exits 5 when no window shows it; outside Herdr, in the frontmost window.
Exit status: 0 done, 1 refused, 2 invalid arguments, 3 herdr-vgui not running,
4 nothing yet (no notes, no event), 5 not found, 6 busy (a dialog is open),
7 timed out, 8 unsupported on this platform or by this app version.";

const BROWSER: &str = "\
herdr-vgui browser open URL|FILE [--workspace ID] [--no-focus] [--beside|--tab]
    Show a web address, or a local HTML file, in a browser tab of the running
    herdr-vgui. The tab joins the caller's own workspace (HERDR_WORKSPACE_ID),
    or the frontmost one outside Herdr. Showing the same page again from the
    same pane reuses and reloads its tab. Bare hosts such as localhost:3000
    are accepted. A file is served with the other files in its folder.
    A file opened from a Herdr pane goes in a split next to that terminal,
    which stays in view and keeps the keyboard; a web address takes a tab of
    the group in use. --beside and --tab choose instead.
herdr-vgui browser reload
    Reload the pages this pane opened, for example after editing the file.
herdr-vgui browser feedback [--wait SECONDS]
    Print the notes the user sent about this pane's pages and have not been
    delivered yet. With --wait, wait up to SECONDS (at most 600) for them.
    Notes are otherwise typed into this pane as a prompt once it is idle.
herdr-vgui browser list
    List page tabs with their IDs.
herdr-vgui browser close|back|forward|text TAB
    Close a page tab, go back or forward in it, or print its visible text.
herdr-vgui browser navigate TAB URL
    Load another web address in a page tab.
herdr-vgui browser screenshot TAB PATH
    Save a PNG of the page (macOS).
herdr-vgui browser skill
    Print the agent skill that explains these commands.
herdr-vgui browser example
    Print an example explainer page built on the kit herdr-vgui serves to local
    pages at /.herdr/kit.css and /.herdr/kit.js.
Exit status: 0 done, 1 refused, 2 invalid arguments, 3 herdr-vgui not running,
4 no notes (feedback), 5 no such tab or workspace, 6 busy, 7 timed out,
8 unsupported on this platform.";

fn family(name: &str) -> &'static str {
    match name {
        "status" => {
            "herdr-vgui status\n    Whether herdr-vgui runs, its version, protocol, windows, and hosts.\n    Exits 3 when it does not run."
        }
        "skill" => "herdr-vgui skill\n    Print the agent skill describing these commands.",
        "app" => {
            "herdr-vgui app focus|hide|quit\n    Bring the app forward, hide it, or quit it. Quitting leaves Herdr\n    and its terminals running."
        }
        "window" => {
            "herdr-vgui window [list]\n    The app's windows, with IDs for --window.\nherdr-vgui window new [--session NAME]\n    Open another window: of the caller's own Herdr session, of a named\n    local session, or outside Herdr of the frontmost window's host.\nherdr-vgui window focus ID\nherdr-vgui window fullscreen [on|off|toggle]\nherdr-vgui window size [WIDTHxHEIGHT]\n    Print the window's size, or resize it. Windows cannot be moved.\nherdr-vgui window detach|reconnect\n    Detach from, or reconnect to, the window's selected host."
        }
        "ui" => {
            "herdr-vgui ui sidebar [on|off|toggle]\nherdr-vgui ui statusbar [on|off|toggle]\nherdr-vgui ui font-size +|-|reset|POINTS\n    For this window and session; settings are changed with `config`."
        }
        "tab" => {
            "herdr-vgui tab [list]\n    The app's own tabs: pages, code, reviews, the orchestrator, Devices.\n    Terminal tabs belong to Herdr: use `herdr tab`.\nherdr-vgui tab focus|close ID\n    Show a tab, switching to its workspace, or close it."
        }
        "code" => {
            "herdr-vgui code open FILE[:LINE]\n    Show a local file read-only in a code tab, at LINE.\nherdr-vgui code edit FILE[:LINE]\n    Open it in your terminal editor ($VISUAL, $EDITOR) in a new pane."
        }
        "devices" => {
            "herdr-vgui devices [open]\n    Open the Devices overview tab in the caller's workspace."
        }
        "orchestrator" => {
            "herdr-vgui orchestrator [open] [--repo PATH]\n    Open the orchestrator of the caller's checkout, or of PATH.\nherdr-vgui orchestrator items|issues|prs [--repo PATH]\n    List what it last synced, from its local database (no network).\n    Runs here; herdr-vgui need not run. Exits 4 before its first sync."
        }
        "timeline" => {
            "herdr-vgui timeline RUN [--repo PATH] [--after SEQ] [--limit N]\n    What herdr-vgui recorded for the run with ID RUN (as `orchestrator`\n    shows it): dispatch, prompts, checkpoints, review notes, merge, stop.\n    The newest N entries (default 50, at most 200), oldest first; with\n    --after, the N entries after sequence number SEQ, so `next` in the\n    JSON continues. --repo keeps only the run in PATH's repository.\n    Runs here; herdr-vgui need not run. Exits 4 when there are none."
        }
        "cost" => {
            "herdr-vgui cost [--run ID] [--repo PATH] [--since YYYY-MM-DD]\n    Estimated spend of the agents on this machine, from the Claude Code and\n    Codex transcripts herdr-vgui scanned into its ledger: the total, each\n    model, and each run (dispatched runs are matched by their worktree;\n    the rest are unattributed, per repository). --run keeps one run,\n    --repo the runs of PATH's repository, --since the days from that\n    local date. List-price estimates, not invoices; override prices in\n    pricing.toml beside config-gpui.toml. Runs here; herdr-vgui need not\n    run. Exits 4 when nothing was recorded."
        }
        "review" => {
            "herdr-vgui review [open]\n    Open the review of the caller's workspace's uncommitted changes.\nherdr-vgui review verdict approve|changes|ready --run ID [--repo PATH] [--note TEXT]\n    Record a verdict on the run with ID RUN in herdr-vgui's ledger: ready\n    hands its work to review, approve or changes judge it. From a Herdr\n    pane in a run's worktree you act as that run's member and need a role\n    with review; a run's own agent may only mark it ready. The company's\n    policy decides; a refusal is recorded in the run's timeline and exits 1,\n    as does a verdict the run's review state cannot take. --repo keeps only\n    the run in PATH's repository. Runs here; herdr-vgui need not run."
        }
        "gate" => {
            "herdr-vgui gate status --run ID [--repo PATH]\n    Where each quality gate of the run stands: pending, running, fixing,\n    passed, failed (round n of N, with its findings), or error, as\n    herdr-vgui's ledger last recorded it. --repo keeps only the run in\n    PATH's repository. Runs here; herdr-vgui need not run. Exits 4 when no\n    gate has run on it.\nherdr-vgui gate run e2e|review --run ID\n    Start the end-to-end tests (npx e2e) or the code review (ocr) on the\n    run in herdr-vgui, as its Run gates button does: a failure sends the\n    run's agent a fix task and runs the gate again, up to the company's\n    max_rounds. The company's policy decides each step; one its matrix\n    sets to confirm waits for the user in the app. The run must be listed\n    by an orchestrator of the window and be on this machine."
        }
        "budget" => {
            "herdr-vgui budget [status]\n    The chosen company's estimated spend in its budget period (day, week,\n    or month, from local midnight), against its soft and hard budgets.\n    Past the hard budget agents may not start new work. Runs here;\n    herdr-vgui need not run. Exits 4 when the company sets no budget."
        }
        "notes" => {
            "herdr-vgui notes [list]\n    Every worktree note, most recently edited first.\nherdr-vgui notes get|clear\nherdr-vgui notes set TEXT...\n    The note on the caller's checkout (its repository and branch), or the\n    focused workspace's outside a Herdr pane. Notes are one line of at most\n    500 characters. `list` and `get` exit 4 when there is none."
        }
        "feedback" => {
            "herdr-vgui feedback [--wait SECONDS]\n    Notes the user sent this pane: page, review, and terminal notes that\n    were not typed into it. Exits 4 when there are none."
        }
        "checkpoint" => {
            "herdr-vgui checkpoint [list]\n    The current directory's checkout's checkpoints, newest first.\nherdr-vgui checkpoint create [LABEL...]\n    Take one now.\nherdr-vgui checkpoint diff CHECKPOINT [CHECKPOINT]\n    What changed between two, or since one in the working tree (untracked\n    files included).\n    These run here, on the current branch; herdr-vgui need not run.\nherdr-vgui checkpoint restore [CHECKPOINT]\n    Open the caller's checkout's checkpoints dialog in herdr-vgui with\n    CHECKPOINT chosen; the user confirms the restore there."
        }
        "scripts" => {
            "herdr-vgui scripts [list]\n    The current directory's repository's worktree scripts\n    (.herdr/worktree.toml). Runs here; herdr-vgui need not run.\nherdr-vgui scripts setup|run\n    Run one in a new tab of the caller's workspace (setup: linked worktrees\n    only). herdr-vgui asks before running a script it has not seen. The\n    archive script runs only when a worktree is removed in herdr-vgui."
        }
        "teleport" => {
            "herdr-vgui teleport --to HOST\n    Open the teleport dialog for the caller's linked worktree, reviewing\n    HOST (a host ID or label). The user confirms the move there."
        }
        "fan-out" => {
            "herdr-vgui fan-out PROMPT... [--agent KIND[:COUNT]]...\n    Open the fan-out dialog for the caller's repository with PROMPT and\n    these agents (claude, codex, ...; at most 6 in all) chosen once the\n    host's agents are known. The user starts it there."
        }
        "persona" => {
            "herdr-vgui persona [list]\n    The bundled agent personas: id, name, and summary. The orchestrator's\n    dispatch dialog and the fan-out dialog can put one ahead of a prompt.\nherdr-vgui persona show ID\n    Print a persona's role text, as an agent receives it. Exits 5 for an\n    unknown ID. Both run here; herdr-vgui need not run."
        }
        "company" => {
            "herdr-vgui company [list]\n    The company profiles in companies/ beside config-gpui.toml, and which\n    one agents work for (`default`, the implicit company, when none is\n    chosen).\nherdr-vgui company show [SLUG]\n    A company's repositories, goal, roles, members, budgets, and\n    permission levels; the chosen one without SLUG. Exits 5 for an\n    unknown SLUG.\nherdr-vgui company use SLUG\n    Work for SLUG (or `default`) from now on. A running herdr-vgui\n    follows within seconds. All run here; herdr-vgui need not run."
        }
        "org" => {
            "herdr-vgui org [list] [--company SLUG]\n    The organization chart of the chosen company, or of SLUG: each member\n    under the one it reports to, with its role, persona, and agent. Runs\n    here; herdr-vgui need not run. Exits 4 when the company has no members."
        }
        "routine" => {
            "herdr-vgui routine [list] [--company SLUG]\n    The scheduled routines of the chosen company, or of SLUG: schedule\n    (minute hour day-of-month month day-of-week, local time), whether it\n    is on, when it runs next, and when it last came due. Runs here;\n    herdr-vgui need not run. Exits 4 when the company has no routines.\nherdr-vgui routine run NAME [--company SLUG]\n    Open the routine's dispatch dialog in herdr-vgui, filled in from the\n    routine, in the workspace of its repository (else the caller's). The\n    user confirms the dispatch there; nothing starts on its own."
        }
        "autopilot" => {
            "herdr-vgui autopilot [status]\n    The chosen company's autopilot mode (off or supervised), how many\n    proposals wait for approval, and its last plan. Runs here; herdr-vgui\n    need not run.\nherdr-vgui autopilot queue\n    The proposals waiting for approval, each with its reason, member,\n    repository, and issue. Runs here. Exits 4 when none waits. Approving\n    or rejecting happens only in herdr-vgui's Autopilot window.\nherdr-vgui autopilot stop\n    Emergency stop: turn every company's autopilot off in the running\n    herdr-vgui at once and clear the waiting proposals."
        }
        "pr" => {
            "herdr-vgui pr [status]|checks\n    The pull request of the caller's workspace's branch, as herdr-vgui last\n    looked it up (selected host only; sign in to GitHub first). Exits 4\n    when there is none.\nherdr-vgui pr comments\n    Its review comments (the workspace must be the focused one).\nherdr-vgui pr open\n    Open it in a browser tab."
        }
        "host" => {
            "herdr-vgui host [list]\n    The window's hosts and their status. Herdr's `machine` command\n    manages saved hosts.\nherdr-vgui host select ID\n    Show that host in the window, as choosing it in the sidebar does."
        }
        "cloud" => {
            "herdr-vgui cloud [list]\n    Saved cloud machines (herdr-vgui need not run).\nherdr-vgui cloud add\n    Open the settings that add a machine. A machine is never created or\n    destroyed from the command line."
        }
        "ports" => {
            "herdr-vgui ports [list]\n    Ports the caller's workspace's processes listen on, and forwards.\n    Listening ports are known only while show_listening_ports is on.\nherdr-vgui ports forward|unforward PORT\n    Forward a port of the workspace's SSH host to this machine, or stop.\nherdr-vgui ports open PORT\n    Show localhost:PORT in a browser tab, forwarding it first if remote."
        }
        "processes" => {
            "herdr-vgui processes [--pane ID]\n    The processes under a pane (default HERDR_PANE_ID), with CPU and\n    memory. Runs here; herdr-vgui need not run."
        }
        "usage" => "herdr-vgui usage\n    AI plan usage on the window's selected host.",
        "system" => {
            "herdr-vgui system\n    The window's selected host's load, when herdr-vgui samples it."
        }
        "search" => {
            "herdr-vgui search symbol|file QUERY... [--limit N]\n    Go to Symbol or Go to File over the current directory's checkout,\n    printing paths relative to its root. Runs here; herdr-vgui need not run."
        }
        "config" => {
            "herdr-vgui config [path]\n    The settings files.\nherdr-vgui config get KEY\n    The setting's value, as TOML: your override, else the default.\nherdr-vgui config set KEY VALUE\nherdr-vgui config unset KEY\n    Change a setting in config-gpui.local.toml. VALUE is read as TOML\n    (14, true, [\"a\"], { show = true }), else as text. A value or key\n    herdr-vgui would not load is refused and the file left as it was.\n    A running herdr-vgui applies the change at once. KEY is dotted, such\n    as terminal.size. Unsetting a key that is not set exits 4.\nherdr-vgui config check\n    Report settings that do not load and unknown keys, and, when herdr-vgui\n    runs, fonts that are not installed; exits 1 when there are any.\nherdr-vgui config reload\n    Reread Herdr's config and this app's.\nOnly reload needs herdr-vgui running."
        }
        "theme" => {
            "herdr-vgui theme [list]\n    The themes there are; * marks the selected one.\nherdr-vgui theme set NAME...\n    Choose and save a theme, or light:NAME,dark:NAME to follow the\n    system appearance. Saved even when herdr-vgui is not running."
        }
        "font" => {
            "herdr-vgui font [list]\n    The installed font families.\nherdr-vgui font set NAME...\nherdr-vgui font reset\n    The font of every face; reset goes back to the default.\nThese need herdr-vgui running, which knows the installed fonts."
        }
        "keybinds" => {
            "herdr-vgui keybinds [list]\n    The window's shortcuts.\nherdr-vgui keybinds check\n    Herdr's custom commands this client cannot reach; exits 1 if any."
        }
        "caffeine" => {
            "herdr-vgui caffeine [status]\nherdr-vgui caffeine on|off|toggle [--for 90s|30m|2h]\n    Keep the display and the machine awake. With --for (at most 24h),\n    caffeine turns off then, unless it was changed in the meantime."
        }
        "sound" => {
            "herdr-vgui sound [list]\n    The notification sounds.\nherdr-vgui sound play [done|request]\n    Play one now, from the file Herdr's sound settings name or the\n    built-in one."
        }
        "bell" => "herdr-vgui bell\n    Ring the system bell, as a terminal bell does.",
        "events" => {
            "herdr-vgui events [--after CURSOR] [--wait SECONDS] [--kind KIND]... [--follow]\n    What happened since CURSOR, the INSTANCE:SEQ the last call printed:\n    windows and tabs opening and closing, notes, and host status. A cursor\n    from an earlier app run gets everything this run kept. --follow keeps\n    printing until interrupted. Kinds:\n    window_opened, window_closed, window_focused, tab_opened, tab_closed,\n    feedback, note, host."
        }
        "wait" => {
            "herdr-vgui wait feedback|window|online|tab-closed ID [--timeout SECONDS]\n    Wait (default 60, at most 600 seconds). Exits 4 when time runs out."
        }
        "run" => {
            "herdr-vgui run COMMAND\n    Run an app command by its [keybindings] name, as the command palette\n    does, for example toggle_sidebar. See `commands`."
        }
        "commands" => "herdr-vgui commands\n    The commands `run` accepts, with their shortcuts.",
        "logs" => {
            "herdr-vgui logs [--lines N] [--path]\n    The app's latest log records (default 100, at most 5000), or the log file's path.\n    Runs here; herdr-vgui need not run. Exits 4 when there is no log yet."
        }
        "update" => {
            "herdr-vgui update [status]\nherdr-vgui update check\n    Ask for the latest release. Never downloads or installs. Local\n    builds report updates as off."
        }
        "diagnostics" => {
            "herdr-vgui diagnostics bundle PATH\n    Write build information, settings diagnostics, your settings\n    overrides, and recent logs to a new file at PATH for a bug report,\n    with home paths shortened and secret-looking values redacted. Read\n    it before sharing. Never replaces an existing file. Runs here."
        }
        "integrations" => {
            "herdr-vgui integrations [list]\n    The agent integrations Herdr offers the window's host. Install them\n    from herdr-vgui's integrations settings.\nherdr-vgui integrations install-skill\n    Install or update the agent skill for Claude Code and other agents.\n    Runs here; herdr-vgui need not run."
        }
        _ => "",
    }
}

/// Usage for one family, or the list of families.
pub(super) fn usage(name: Option<&str>) -> String {
    match name {
        Some("browser") => BROWSER.to_owned(),
        Some(name) => format!("{}\n\n{COMMON}", family(name)),
        None => {
            let mut text = String::from("herdr-vgui COMMAND ... [--json] [--window ID]\n\n");
            for (name, summary) in FAMILIES {
                text.push_str(&format!("  {name:<14}{summary}\n"));
            }
            text.push_str("\nRun `herdr-vgui COMMAND --help` for one command's usage.\n\n");
            text.push_str(COMMON);
            text
        }
    }
}
