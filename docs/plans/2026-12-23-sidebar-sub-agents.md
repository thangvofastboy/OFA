Status: plan reviewed 2026-12-23

# Sidebar sub-agents: the focused Claude agent's sub-agents under its row

Path: full
Branch: `feat/sidebar-sub-agents` (worktree `OFA-f9-subagents`, base `53e8b3c8`).
Revision 3: advisor rounds 1 and 2, then the team lead's points A to E (2026-12-23).

## Goal and scope

User request: "in the left sidebar, add a setting that turns showing the current agent's
sub-agents on or off; update the mobile app too".

- Desktop: under the row of the **focused** agent of the **selected, local** host, when that
  agent is Claude Code, show a few compact rows, one per sub-agent: state mark, label,
  elapsed time. A new setting `show_sub_agents` (default `true`) turns it off. It is in
  Settings > Sidebar and reachable from the CLI as `ofa config set show_sub_agents false`.
- Phone (Android, `android/`): in the Agents tab, under the focused agent's row, the same
  compact rows. A phone-local toggle in Settings > "Features shown" (default on).
- The parser must report named background teammates correctly. Today they never end:
  see P0.
- Not in scope: sub-agents of agents that are not focused; non-Claude agents; agents on an
  SSH/WSL host (their transcripts are on the other machine); the collapsed rail; the Hub's
  `FleetAgentsTab`, the phone's terminal header and side drawer; stopping a sub-agent;
  shells, plan and changed files (the Claude drawer and the phone's Dev loop > Activity
  already show them); any change to Herdr, the wire protocol or the phone HTTP API shape.

## How it looks, by example

Focused agent `claude` in pane `p3`, whose transcript holds three sub-agents:

```
● claude · api-server                 working
   ● Explore auth flow                    1m
   ✓ Write migration tests               42s
   ✗ Lint the crate                       8s
```

- Marks and colours are the Claude drawer's (`window/claude_drawer/activity.rs::claude_job_row`):
  running `●` palette[3], done `✓` palette[2], failed `✗` palette[1], stopped `■` muted.
- Order is `Activity::sub_agents`' own: running first in start order, then ended, newest first.
- Shown: every running one, plus ended ones whose `ended` is within the last 10 minutes
  (an ended job without `ended` is treated as old and hidden). At most 4 rows; beyond that
  one muted row "còn {} mục" / "{} more" (existing key in `i18n/vi/claude.tsv`).
- Empty label: "(no description)" (existing key).
- Elapsed: `Job::elapsed(now)` formatted by `activity::elapsed` (`12s`, `3m`, `1h 05m`);
  omitted when unknown.
- Nothing at all (no placeholder) when: the setting is off; the focused pane is not Claude;
  Herdr names no session and the cwd fallback is ambiguous (below); no transcript; nothing
  to show after the filter; the selected host is not local or not connected; the read is
  for another pane, terminal or daemon boot.
- The agent row itself is unchanged: its status dot still comes only from the daemon's
  snapshot (`agent.agent_status`); the sub-agent rows never feed it.
- Clicking a sub-agent row does what clicking its agent row does (focus the pane). No menu.

Phone, Agents tab, focused agent (accent border) followed by an indented column of rows
`● Explore auth flow   1m` in `bodySmall`, tint by state as `DevLoopPanels.kt::JobRow`.

## P0: named teammates never end (parser fix)

Evidence (team lead's probe, confirmed by reading the transcript
`~/.claude/projects/-home-thangvo-Documents-Project-OFA/99dd9700-….jsonl`): `activity::parse`
reports 3 sub-agents, all `State::Running` with `ended: None`, though all finished long ago.

Shapes seen in that transcript:

- Spawn: `assistant` `tool_use` `name: "Agent"`, `input: {description, name: "f1-tabs",
  run_in_background, …}`; its `tool_result` line has `toolUseResult: {status:
  "teammate_spawned", agentId, agent_id, teammate_id: "f1-tabs@session-…", name: "f1-tabs"}`.
  `tool_result` already treats `teammate_spawned` as launched, so the job stays Running.
- A teammate finishing its turn: a `type: "user"` line, not sidechain, whose
  `message.content` is a **string**:
  `Another Claude session sent a message:\n<teammate-message teammate_id="f1-tabs" color="blue">\n{"type":"idle_notification","from":"f1-tabs","timestamp":"2026-12-22T14:00:46.483Z","idleReason":"available","result":"…"}…`.
  No `<task-notification>` ever names it, so `notification()` never ends it.
- Waking it again: an `assistant` `tool_use` `name: "SendMessage"`, `input: {to: "f1-tabs",
  message: …}`.

Fix, all in `crates/ofa/src/claude_session/activity.rs` (519 lines, stays under 1000):

1. **Index by name.** In `tool_result`, when the result has `name` (string) and the status is
   `teammate_spawned`, also `self.jobs.insert(name, job)`. A later spawn with the same name
   overwrites the entry, so the name points at the newest job.
2. **Idle → Done.** In `notification(text, at)` (reached from `user` string content, `user`
   text blocks and `queue-operation` lines, never from sidechain lines), also scan
   `text.split("<teammate-message ")`, at most `MAX_ITEMS` parts. In each part: the attribute
   `teammate_id="…"` from the tag's first line (at most 128 characters, no `"`), then the text
   after the tag's closing `>`, trimmed, parsed with
   `serde_json::Deserializer::from_str(..).into_iter::<Idle>().next()` into
   `#[derive(Deserialize)] struct Idle { #[serde(rename = "type")] kind: String, from: String, timestamp: Option<String> }`
   (unknown fields ignored, so the free-text `result` is never kept). Act only when
   `kind == "idle_notification"` and `from == teammate_id` and the name is indexed. The end
   time is the JSON `timestamp`, else the line's `at`. The job ends as `State::Done` through
   `end()` (which only moves a Running job).
3. **Wake.** In `tool_use` (main chain only, as today), `name == "SendMessage"` with
   `input.to` a string naming an indexed job: if that job is `Done`, set it back to
   `Running`, `ended = None`, keep `started`. Record the wake time in a parser-only map
   `woke: HashMap<(Kind, usize), i64>`.
4. **Duplicates and order.** A queued message may show twice (a `queue-operation` line, then
   the `user` line). An idle notification whose time is not after the job's last wake is
   ignored, so a stale copy cannot end a woken job.
5. **No new state.** `State::Done` is reused: `Job`'s JSON (`/api/claude/activity`,
   `remote/devloop/read.rs`), the drawer and Android's `toClaudeActivity` stay unchanged
   (checked: `State` serialises `snake_case`, Android reads `state` as a free string).
6. **Untrusted text.** Only the exact tag and JSON shape count; a teammate's `result` text
   that itself contains `<teammate-message` is just another part and needs a valid
   `teammate_id` that matches its own `from` and an indexed name, which free text cannot
   create (names are indexed only from `teammate_spawned` results).
7. **Known limit, accepted:** `TAIL` is 1 MiB. A teammate spawned before the tail has no job,
   so its later idle notifications and wakes are ignored, and a long session shows only the
   teammates spawned within the tail.

Tests (in the existing `crates/ofa/src/claude_session/tests/sub_agents.rs`, fixture lines built
in the test): spawn + `teammate_spawned` + idle → Done with the idle's `ended`; idle then
`SendMessage` → Running, `ended` None, `started` kept; wake then a stale duplicate idle (older
timestamp) → still Running; idle from another name, a mismatched `from`, a non-idle `type`,
malformed JSON, a sidechain line → no change; a name spawned twice → the idle ends the newer
job; JSON round-trip of the resulting `Activity` unchanged in shape.

## Desktop design

### Setting (`show_sub_agents`)

Mirror every `show_sidebar_search` touchpoint (grep `show_sidebar_search\|ShowSidebarSearch`):

| File | Change |
|---|---|
| `crates/ofa/src/config.rs` (984 lines; budget +6, must stay ≤ 1000) | field `pub show_sub_agents: bool` in the sorted `Config` (after `show_sidebar_search`), `true` in `Default`, `show_sub_agents: Option<bool>` in the raw settings struct, `config.show_sub_agents = settings.show_sub_agents.unwrap_or(true);` in parse. One-line doc comment at most |
| `crates/ofa/src/config/preferences.rs` | `Preference::ShowSubAgents(bool)` (enum order as the file keeps it) and its arm `(None, "show_sub_agents", Some(value.into()))` |
| `crates/ofa/src/settings_window/pages/sidebar.rs` | a row after "Show search": id `sidebar-show-sub-agents`, title `tr("Show sub-agents")`, description `tr("Under the focused Claude Code agent, its sub-agents and how long each ran.")`, control `self.preference_toggle("sidebar-show-sub-agents-toggle", …, Preference::ShowSubAgents(!…), cx)` |
| `crates/ofa/src/i18n/vi/settings.tsv` | `Show sub-agents\tHiện sub-agent` and the description `\tDưới agent Claude Code đang chọn: các sub-agent của nó và thời gian mỗi cái đã chạy.` |
| `crates/ofa/config-gpui.example.toml` | `show_sub_agents = true` beside `show_sidebar_search`, with a one-line comment |
| `crates/ofa/README.md` | one sentence next to the sidebar search paragraph (~line 690) |
| `config/window_presets.rs` | unchanged: Focus/Workbench do not touch it |

CLI: no new command. `ofa config get|set|unset KEY` is generic (`control/client/help.rs`) and
refuses unknown keys, so `show_sub_agents` is reachable once the field parses. `docs/cli.md`
needs no new row. The `ofa-browser` skill table is unchanged.

### Reading (off the UI thread, bounded)

1. **No new shared helper.** `remote/devloop/read.rs::claude_activity` stays as it is (the
   phone's path). The sidebar read composes the same public pieces (`remote::pane_get`,
   `gather::session_key`, `gather::locate_pane`, `activity::read`) and adds a `Located`
   cache. It does **not** use the drawer's `process_config` (`cfg(target_os = "linux")`) or
   the launch records: `launch: None`, as the phone's path.
2. **State** (new `crates/ofa/src/sidebar/sub_agents.rs`, `pub(crate)` only where needed):
   ```rust
   /// Which terminal a read belongs to. Herdr reuses pane ids, so the pane id alone
   /// is not enough (as `claude_drawer/read.rs` checks `terminal_id` and the boot).
   #[derive(Clone, Debug, PartialEq, Eq)]
   pub(crate) struct ReadKey {
       boot_id: String,
       endpoint: String,            // the endpoint id the read was asked of
       pane_id: String,
       terminal_id: Option<String>, // from `pane.get`; None until the first answer
   }

   #[derive(Debug, Default)]
   pub(crate) struct SubAgents {
       jobs: Vec<Job>,         // the last read's, unfiltered; `shown` filters at render
       key: Option<ReadKey>,   // what `jobs` and `located` belong to
       /// The session the last read resolved, reused while Herdr names the same one.
       located: Option<(String /*session key*/, Located)>,
       read_at: Option<Instant>,
       reading: bool,
       /// The focused agent's status at the last read, to read once when it changes.
       status: Option<AgentStatus>,
   }
   ```
   `HerdrWindow` gains `pub(crate) sub_agents: crate::sidebar::sub_agents::SubAgents` (sorted
   position inside the keep-sorted block of `window.rs`), and `_sub_agents_poll: Task<()>`.
   `window/construct.rs` creates the task in a `let` before the struct literal and adds both
   fields in sorted position.
3. **Ask** (`HerdrWindow::sub_agents_ask(&mut self, now: Instant) -> Option<Ask>`, UI thread,
   no I/O). Three kinds of gate, kept apart so rows do not vanish when the app goes behind
   another one:
   - *Show gates*: `config.show_sub_agents`; `sidebar_visible`; agent rows are drawn
     (`config.show_agents || !config.layout.mode.lists_workspaces()`);
     `pr_origin() == Some(Origin::Local)`; `live.status.is_connected()`; the selected
     endpoint's snapshot has an agent with `focused` and `agent.as_deref() == Some("claude")`;
     the endpoint has a socket path; and the held `key`'s `endpoint`, `boot_id` and `pane_id`
     equal the current ones (a host switch, a reconnect to a restarted daemon or a focus
     change fails this one). When one fails: clear `jobs`, `key`, `located`, `read_at`,
     `status` (the `reading` flag stays, so a late read is dropped by apply), `cx.notify()`
     only if rows were held. The last condition only clears and then asks for the new pane;
     the others also return `None`.
   - *Freeze*: while `device_drag` or `workspace_drag` is `Some`, neither clear nor apply
     changes `jobs` (no row height changes mid-drag); return `None`.
   - *Read gates* (pause only, keep rows): `power::foreground()`; not `reading`; and one of:
     no `key` yet (ask at once); the agent's `agent_status` differs from `status` (ask at
     once, so a turn's end is read once); or `read_at` older than `power::scale(INTERVAL)`
     (5 s, as the drawer and `claude_status`) **and** (the agent is `Working` or a held job
     is `Running`). Background teammates keep running while their parent is idle, hence the
     second half. An idle agent with nothing running is not read again.
   `Ask { boot_id, cached: Option<(String, Located)>, cwd_shared: bool, endpoint, home,
   pane_id, socket, terminal_id: Option<String> }`. `cached`/`terminal_id` come from the held
   state when the pane is the same. `cwd_shared` is true when another Claude agent of the same
   snapshot sits in a pane with the same cwd (`snapshot.panes`, `foreground_cwd` else `cwd`,
   as `follow_focused_pane` picks).
4. **Read** (`fn read(ask: Ask) -> Read`, background executor, blocking):
   `info = remote::pane_get(&socket, &pane_id)`; `terminal = info["terminal_id"]`;
   `key = gather::session_key(&info)`. When `terminal` equals `ask.terminal_id` and `key` is
   `Some` and equals the cached key, reuse the cached `Located` (as the drawer's
   `AskKind::Tail` does); else `locate_pane(&allowed_roots(cost::claude_roots(), &home),
   Pane { cwd: info["cwd"], info: Some(&info), launch: None })`. A fallback result (the `true`
   of `locate_pane`) is used only when `!cwd_shared`, and is never cached (no key). Then
   `activity::read(&located)`, keeping only `sub_agents`. Any error gives empty jobs and no
   cache. `Read { jobs, key: ReadKey { boot_id, endpoint, pane_id, terminal_id: terminal },
   located: Option<(String, Located)> }`. Cost per read: one API call, the 1 MiB transcript
   tail and up to `MAX_SUB_AGENT_FILES` (4) sub-agent tails, as one drawer refresh;
   `locate::find`'s walk over project folders runs only when the pane, its terminal or its
   session changes.
5. **Poll task**: like `_claude_poll` in `construct.rs`: a 1 s timer loop
   (`power::scale(Duration::from_secs(1))`), which only calls `sub_agents_ask` (cheap) and
   runs `read` on the background executor when it returns `Some`; breaks when the window is
   gone. The 1 s tick only makes a focus or status change show within a second; reads stay at
   one per 5 s per window at most.
6. **Apply** (`apply_sub_agents(&mut self, read)`): always sets `reading = false`; drops the
   rest when a drag is active (and leaves `read_at` as it was, so the next tick reads again),
   when `read.key`'s `endpoint`, `boot_id` or `pane_id` is no longer the current focused
   Claude agent's, or when a show gate fails. A changed `terminal_id` against the held key
   replaces the rows rather than merging. Else sets `jobs`, `key`, `located`, `read_at`,
   `status`; `cx.notify()` when `jobs` changed or any job runs (so elapsed moves every 5 s).
   The window notifies the cached `SidebarView` itself (`sidebar/view.rs`), so no extra
   wiring.
7. **Render check**: `sub_agent_rows` also checks `config.show_sub_agents` and that the held
   `key` matches the current endpoint, boot and focused pane, so stale rows never paint even
   before the poll clears them.

Known limit: when Herdr starts a new terminal in the same pane id within one boot, the old
rows can show until the next read (the snapshot carries no terminal id to check sooner). If
the new terminal is not Claude, the show gate hides them within a second; if it is, the next
read (at once on a status change, else ≤ 5 s) replaces them by its new `terminal_id`.

### Rendering and geometry

- New `crates/ofa/src/sidebar/render/sub_agent_rows.rs`, a standalone element as
  `sidebar/note_line.rs` is (no `RowLayout` change). Pure filter
  `fn shown(jobs: &[Job], now: i64) -> (Vec<&Job>, usize /*hidden*/)` with the 10-minute and
  4-row rules, and `HerdrWindow::sub_agent_rows(&self, agent, row_cx) -> Option<Div>` with
  the render check above. Row height `line_height(font)`, text `font.size * 0.85`, indented
  by the agent row's content x plus one `look.nest_indent()`, debug selectors
  `sub-agent-{pane}-{i}` and `sub-agents-more-{pane}`. Each row has its own click listener
  (no separate hit-test arithmetic).
- Mark and colour: make the drawer's mapping one `pub(crate) fn job_mark(state, theme) ->
  (&'static str, u32)` in `window/claude_drawer/activity.rs`, used by both.
- Hooks, one each, after `agent_cell(...)` in `sidebar/render/agent_rows.rs:102` and
  `sidebar/render/device_tree.rs:99`: wrap the cell and the rows in one `div().flex_col()`
  child, so the cell keeps its id, listeners and selection marks, and `count`, `children` and
  `focused` stay as they are. `sidebar/render.rs` (986 lines) gains only one `mod` line.
- Geometry checked (2026-12-23): the sidebar has no per-row height arithmetic for agent rows.
  Scrolling to the focused row (`render.rs:645-668`, `scroll_to_item(child)`) and the pinned
  host headers (`host_row.rs::host_headers`, `scroll.bounds_for_item(child)`) use measured
  bounds by child index, so one wrapper child per agent keeps every index and lets the
  measured height include the sub-rows. Workspace reorder (`reorder.rs`) drags workspace rows
  only; device reorder (`device_drag.rs`) folds the list to its headers while lifted, so
  agent rows are not drawn then. The freeze above covers the frames around a drag. Hover
  menus (`hover.rs`) are for workspace rows. The collapsed rail (`rail.rs`) draws no
  `agent_cell` and gets no rows. A configured `row_gap` (`agent_row_gap`) still applies to
  the wrapper's top, not between sub-rows.
- Status dot: the agent cell is built exactly as today; the layout test checks its status
  mark is unchanged with rows present.

### Risks

- **Wrong session:** the cwd fallback can pick another pane's session in the same folder;
  handled by `cwd_shared`. Herdr's `agent_session` is preferred whenever present.
- **Pane id reuse / reconnect / host switch:** handled by `ReadKey` (boot, endpoint, pane,
  terminal), with the limit above.
- **Cost:** reads only while every gate in step 3 holds; at most one in flight; 5 s cadence
  scaled by the power profile, and only while the agent works or a sub-agent runs; bounded
  tails (1 MiB + 4 × `SUB_AGENT_TAIL`). The drawer may read the same transcript too while
  open; accepted (no shared cache).
- **Parser change (P0)** also changes what the drawer and the phone's Dev loop show for
  teammates (they now end); intended.
- **Platforms:** no `cfg` gates added. `remote::pane_get` and the transcript paths already
  work on Linux and macOS; Windows behaviour is unproven, as for the drawer.
- **Merge conflicts:** `config.rs`, `preferences.rs`, `window.rs`, `construct.rs` are
  hotspots; additions go in sorted positions, tests in new topic files.
- **Sidebar repaint:** a notify every 5 s while a sub-agent runs relayouts the sidebar
  (cached view); same order as a snapshot change.

## Phone design (Android)

- **Toggle:** add `SubAgents("sub_agents", R.string.sub_agents_feature)` to `AppFeature`
  (`ComputerTabs.kt`). "Features shown" chips, persistence (`hidden_features`) and default on
  come for free. Update its KDoc ("Secondary screens and extras the user can hide").
  `ComputerTabsTest` already checks key uniqueness, not a count.
- **Strings:** `sub_agents_feature` = "Sub-agents" / "Sub-agent", in `res/values/strings.xml`
  and `res/values-vi/strings.xml`. State words are not shown (tint carries state).
- **Data:** existing `Api.claudeActivity(pane, secret)` (`POST /api/claude/activity`); the
  computer answers empty lists for a non-Claude pane. No server change.
- **What gates that route on the computer** (`remote/devloop.rs:281`, `remote/api.rs`): the
  device token (401; the regular feed signs out); `secret_gate` (`api.rs:864`): 403
  `terminal_network` when the computer listens on a local network address without a terminal
  secret, 403 `terminal_secret` when a secret is set and the header is missing or wrong. Only
  a **wrong** secret counts toward the lock-out (`self.fail` runs only when the header is
  present); a missing one does not. Then the handler: 409 `refused` when the frontmost window
  is not local or has no focused pane, or the transcript cannot be read; 504 `unavailable`
  when OFA does not answer in time or has no home folder. There is no Dev loop setting or
  hidden-feature gate on the computer for this route.
- **Requests without a secret are allowed**: a computer on Tailscale or loopback without a
  terminal secret needs none, and a missing header never counts toward the lock-out. A
  `terminal_secret` answer then stops polling as below.
- **New file** `remote/SubAgentRows.kt`:
  - pure `fun shownSubAgents(jobs: List<ActivityJob>, nowSec: Long): Pair<List<ActivityJob>, Int>`
    with the desktop's rules (running + ended ≤ 10 min, max 4, rest counted);
  - pure `fun subAgentsHost(agent: Agent, hosts: List<HostInfo>): Boolean`: true when
    `hosts` is empty or `agent.hostId` is null, or the host with that id is `selected` and not
    `remote` (the API resolves the pane on the computer's selected endpoint);
  - pure `fun stopsPolling(failure: Throwable): Boolean`: true for `ApiError` with status
    401, 403 (any `terminal_*` code), 404 or 409; false otherwise (network errors, 503, 504);
  - `internal object SubAgentStops`: a plain (non-Compose) set of stopped keys, process-wide,
    keyed by `"${server}\u0000${secret.hashCode()}\u0000${paneId}"` for 404/409 and by
    `"${server}\u0000${secret.hashCode()}"` for 401/403 (`server` = `api.origin`). Hoisted out
    of composition so switching tabs, scrolling the lazy list or recreating the item cannot
    restart a refused poll; a new secret (or another pane, for 404/409) gives a new key and
    polls again. Bounded: cleared when it holds more than 64 keys.
  - `@Composable fun SubAgentRows(agent: Agent, hosts: List<HostInfo>, server: String, secret: String?, load: suspend (Agent) -> List<ActivityJob>)`:
    returns early unless `Prefs.shows(AppFeature.SubAgents)`, `agent.focused` and
    `subAgentsHost`. All of its state (`jobs`) lives inside it, so Home never recomposes for
    it. `LaunchedEffect(agent.paneId, agent.status, server, secret)` +
    `lifecycle.repeatOnLifecycle(RESUMED)` (ChatTab's pattern); `rememberUpdatedState(load)`
    so a rebuilt `DeskActions` does not restart it. It skips when either key is in
    `SubAgentStops`. Otherwise it reads once at start (so a status change is read once), then
    every 5 s while `agent.status == "working"` or a held job is `running`, and stops
    otherwise. On a failure where `stopsPolling`: hide the rows, add the key, stop. Other
    failures: hide the rows, retry after 30 s. Never toast, never prompt for or clear the
    secret, never sign out (the regular feed handles those).
- **Hooks:** `DeskActions` (`AgentsTab.kt`) gains
  `val subAgents: suspend (Agent) -> List<ActivityJob> = { emptyList() }`,
  `val subAgentsServer: String = ""` and `val subAgentsSecret: String? = null`; `Home.kt`
  passes `subAgents = { api.claudeActivity(it.paneId, secret.value).subAgents }`,
  `subAgentsServer = api.origin`, `subAgentsSecret = secret.value` (three lines);
  `AgentsTab` calls `SubAgentRows(agent, agents.hosts, actions.subAgentsServer,
  actions.subAgentsSecret, actions.subAgents)` under `AgentRow` inside the existing `Column`.
- Cadence/cost: one small HTTP request per 5 s only while the Agents tab is on screen and
  resumed, with a focused local agent that works or has a running sub-agent; nothing in the
  background.

## Testing

Desktop (new topic files, plus the existing parser test file):
- P0 parser cases in `claude_session/tests/sub_agents.rs` (listed in P0).
- `config/tests/sub_agents.rs`: default true; `Config::parse("")`, `DEFAULT_CONFIG`,
  `show_sub_agents = false`; `Preference::ShowSubAgents(false)` writes `show_sub_agents`.
- `settings_window/controls/tests/sub_agents.rs`: as `sidebar_search.rs`, the toggle asks
  `Preference::ShowSubAgents(!shown)`.
- `sidebar/tests/sub_agents.rs`: `shown` keeps all running, drops ended > 10 min and ended
  without `ended`, caps at 4 and counts the rest. `sub_agents_ask`: each show gate → `None`
  and rows cleared (including another endpoint selected, a new `boot_id`, disconnected);
  drag active → `None`, rows kept; foreground lost or already reading → `None`, rows kept;
  same pane within 5 s → `None`; idle agent with no running job and unchanged status →
  `None`; status change → `Some` at once; focus change → `Some` at once; `cached` and
  `terminal_id` passed only for the same pane; `cwd_shared` set when two Claude panes share a
  cwd. Read resolution (split out as a pure `resolve(info, cached, terminal, roots,
  cwd_shared)` over temp `~/.claude` roots): cached `Located` reused for the same session key
  and terminal; re-resolved on a new key or terminal; fallback refused when `cwd_shared`, not
  cached otherwise. `apply`: drops a read for another pane, endpoint or boot; drops during a
  drag without touching `read_at`; always clears `reading`; a new `terminal_id` replaces the
  rows; notify rule.
- `sidebar/layout_tests/sub_agents.rs` (headless GPUI), in the agents panel and in the Devices
  layout: 0 jobs → no `sub-agent-*` bounds and the focused agent row's height equals a
  neighbour's; 1 job → one row, directly under the agent row; 6 jobs (4+) → 4 rows plus
  `sub-agents-more-{pane}`; setting off or held key for another pane → none; the reveal
  still lands on the focused agent row; the agent row's status mark (its selector or
  colour) is the same with and without rows; a `device_drag` set while new jobs arrive → the
  row count stays as before the drag.

Android: `SubAgentRowsTest.kt` for `shownSubAgents`, `subAgentsHost`, `stopsPolling` and the
`SubAgentStops` key rules (a new secret polls again; the set stays bounded).

Gates: `just format`, `just ci` (format-check, check-file-size, check-sorted, check-i18n,
lint, test). The read path adds no `cfg(target_os)` gate and does not call the drawer's
Linux-only `process_config`; if any task's diff adds a `cfg(` line, that task's done criteria
also require `just lint-linux` and `just lint-windows`. Android:
`cd android && ./gradlew :app:testDebugUnitTest :app:assembleDebug`. Manual: desktop with a
Claude pane running `Task` sub-agents and named teammates (toggle on/off, switch focus,
switch host, restart the daemon, narrow sidebar, long labels, light/dark, drag a device
while a sub-agent ends); phone Agents tab with the same session, toggle in Settings, a wrong
secret once (polling stops, no lock-out), tablet split.

## Open questions (each with a default)

1. Show ended sub-agents? Default: yes, for 10 minutes after they end, max 4 rows.
2. Show rows when Herdr names no session and the newest transcript in the cwd is a guess?
   Default: yes, unless another Claude pane shares that cwd (then nothing).
3. Phone toggle: reuse `AppFeature` (chip in "Features shown") rather than a dedicated
   switch? Default: reuse; it is one enum entry and already persisted.
4. Phone placement: Agents tab only (not terminal header, not side drawer, not Hub)?
   Default: Agents tab only.
5. Include the setting in the Focus/Workbench window presets? Default: no.
6. Remote (SSH/WSL) hosts? Default: not shown; the transcripts are on the other machine.
7. The phone has no `cwd_shared` guard: `/api/claude/activity` answers the cwd fallback
   without saying so, so with two Claude panes in one folder the phone may show the other
   pane's sub-agents where the desktop shows none. Default: accept (the Dev loop > Activity
   screen already has the same behaviour). Alternative: an additive `guessed` field in that
   JSON, ignored by older phones.
8. A teammate's idle notification means "finished its turn", not "exited". Default: show it
   as done (✓); a later `SendMessage` to it shows it running again.

## Phases

Severity and models follow `.claude/skills/feature-workflow`. Base: record
`git rev-parse HEAD` beside each task id when it is handed out. Agents do not commit.

Order: P0 first (P1 and P2 show what the parser reports). P1 tasks run in order (T2 reads
T1's field, T3 reads T2's state). P2 shares no file with P0 or P1 and may start with P1.T1,
after P0 lands.

### P0: parser

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P0.T1 | `claude_session/activity.rs`, `claude_session/tests/sub_agents.rs` | name index from `teammate_spawned`, `teammate-message` idle → Done, `SendMessage` wake, stale-idle guard, bounded untrusted parsing; tests first (red, then green) | `cargo test -p ofa --locked -- claude_session` green; `cargo clippy -p ofa --all-targets --locked -- -D warnings`; `just check-file-size`; a throwaway, uncommitted run of `activity::parse` on the probe transcript reports the finished teammates as `done` | parser over untrusted input | critical | opus high | opus high |

### P1: desktop

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P1.T1 | `config.rs`, `config/preferences.rs`, `settings_window/pages/sidebar.rs`, `i18n/vi/settings.tsv`, `config-gpui.example.toml`, `README.md`, `config/tests.rs` (mod line), new `config/tests/sub_agents.rs`, `settings_window/controls/tests.rs` (mod line), new `settings_window/controls/tests/sub_agents.rs` | the setting, its Preference, Settings row, vi strings, docs, tests | `cargo test -p ofa --locked -- sub_agents` green; `just check-file-size`; `just check-sorted`; `just check-i18n`; `grep -c show_sub_agents crates/ofa/config-gpui.example.toml` = 1 | pattern | normal (additive config key, no migration) | sonnet medium | opus medium |
| P1.T2 | new `sidebar/sub_agents.rs` (+ `mod` in `sidebar.rs`), `window.rs`, `window/construct.rs`, new `sidebar/tests/sub_agents.rs` (+ mod line in `sidebar/tests.rs`) | `ReadKey`, state with `Located` cache, show/freeze/read gates, background read and `resolve`, poll task, apply | `cargo test -p ofa --locked -- sub_agents` green; `cargo clippy -p ofa --all-targets --locked -- -D warnings`; `just check-file-size`; `just check-sorted`; `git diff <base> -- crates/ofa/src \| grep -c '^+.*cfg('` = 0, else also `just lint-linux` and `just lint-windows` | new logic, several files | critical (background task, daemon API socket, reads files under `~/.claude`) | opus high | opus high + advisor |
| P1.T3 | new `sidebar/render/sub_agent_rows.rs` (+ one `mod sub_agent_rows;` line beside `mod agent_rows;` at `sidebar/render.rs:30`), `sidebar/render/agent_rows.rs`, `sidebar/render/device_tree.rs`, `window/claude_drawer/activity.rs` (`job_mark`), new `sidebar/layout_tests/sub_agents.rs` (+ mod line) | filter, rows, both hooks (one wrapper child each), shared mark | `cargo test -p ofa --locked -- sub_agents claude_drawer` green, including the 0/1/4+ rows, drag-freeze, reveal and status-mark cases; `just test-sidebar` when a desktop is available (else state NOT RUN); `just check-file-size`; `wc -l crates/ofa/src/sidebar/render.rs` ≤ 987 | UI, reveal counters | normal | opus medium | opus high |
| P1.T4 | none (verification) | `just format`; `just ci`; manual native check per Testing | `just ci` green on the final tree | gate | normal | main session | advisor (final) |

### P2: phone

| Task | Files | Work | Done when | Difficulty | Severity | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P2.T1 | `android/.../remote/ComputerTabs.kt` (enum entry + KDoc), `res/values/strings.xml`, `res/values-vi/strings.xml`, new `remote/SubAgentRows.kt`, `remote/AgentsTab.kt` (DeskActions fields + one call), `remote/Home.kt` (three lines), new `app/src/test/.../SubAgentRowsTest.kt` | toggle, poller with hoisted stops, rows, pure filter / host gate / stop rules, tests | `cd android && ./gradlew :app:testDebugUnitTest --tests '*SubAgentRows*' --tests '*ComputerTabs*'` green; `./gradlew :app:assembleDebug` builds; `git diff --numstat -- android/app/src/main/java/io/github/thangvofastboy/ofa/remote/Home.kt` shows ≤ 4 added lines | pattern + polling against a lock-out-guarded route | normal (read-only use of an existing API; lock-out handled by stop rules) | sonnet medium | opus medium |

Final build of the `.deb` and APK happens after every feature lands (user's standing rule),
not in this plan.
