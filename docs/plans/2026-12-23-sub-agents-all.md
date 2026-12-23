Status: plan reviewed 2026-12-23

# Sub-agents under every Claude Code agent, tracked continuously

Path: full
Branch: `feat/sub-agents-all` (worktree `OFA-f11-subagents-all`, off `develop` at `051c1630`).
Builds on `docs/plans/2026-12-23-sidebar-sub-agents.md` (shipped in `3f2cc868`).

## Goal and scope

User requests:

1. Show sub-agents under **every** Claude Code agent in the left sidebar, not only the
   focused one.
2. A setting turns "every agent" on or off. `show_sub_agents` stays the master switch.
   The phone gets the same choice.
3. Track sub-agent state all the time, not only while the lead agent is Working.
4. (Added 2026-12-23) An option: sub-agent rows shown expanded by default, or collapsed
   until clicked. The phone gets the same choice.

Measured root cause of "many sub-agents running, one row shown": `activity::read` builds
jobs only from the last 1 MiB (`TAIL`) of the lead's transcript. On session `99dd9700`
(9.9 MB transcript) it found 1 job. That session's `subagents/` folder holds 30
`agent-*.jsonl` + `agent-*.meta.json` pairs. A long-lived teammate's spawn line falls outside
the tail, so its later idle notices and `SendMessage` wakes cannot attach to anything.

Out of scope (each stays as today): agents on SSH/WSL hosts; the local host's agents while
a remote host is selected (see open question 4); the collapsed rail; the Hub; stopping a
sub-agent; any Herdr or wire-protocol change.

## Evidence (read-only probes, 2026-12-23, 1,894 sub-agent files on this machine)

- **Pairs.** Every `agent-<id>.jsonl` has an `agent-<id>.meta.json`. `<id>` equals the
  `toolUseResult.agentId` in the lead's transcript (30 of 30 on `99dd9700`).
- **Meta fields.** All files have `description`, `agentType`, `requestShape` and
  `spawnDepth`. Teammates (983) have `taskKind: "in_process_teammate"`, `name`, `teamName`
  and never `finished`. Non-teammates (`Agent`/`Task`, 911) have `toolUseId`. Since Claude
  Code 2.1.303 a non-teammate's meta gets `"finished": true` when it ends. From 2.1.303 on,
  574 are finished and 4 are not (killed or still open). Before it, 0 of 333 are finished.
  So `finished` is not guaranteed, which is why the staleness rule below exists. 57 have
  `parentAgentId` (nested).
- **The tail of a sub-agent's own jsonl** shows its state only for teammates. 520 of 531
  finished non-teammates end on a user `tool_result`, so for them the tail is useless and
  `finished` is the signal. A teammate's last conversational line (`assistant` or `user`,
  skipping `attachment`, `api-request*`) is `assistant` with `stop_reason` `end_turn` or
  `stop_sequence` when idle (912 of 983). `tool_use`, `None` (streaming), a user
  `tool_result` or a user text mean it is busy, or that it died busy (21, in dead sessions).
  The other 49 that end on `tool_use` shut down: their last block is `SendMessage` with
  `input.message = {"type": "shutdown_response", "approve": true, …}`. For 48 of them the
  lead's transcript also holds `shutdown_approved`, but that line can fall outside the
  lead's tail just as a spawn can.
- **Silence while busy.** The longest gap after an `assistant` `tool_use` line, over every
  file: 1,066 s (an `Agent` tool), then 601 s (`Bash`). None over 30 min. Gaps over 30 min
  follow `end_turn`/`stop_sequence` (110: idle, correct), or a user `tool_result` (25,
  likely a quota wait).
- **Tail size.** The last conversational line sits within the last 16 KiB in 1,892 of 1,894
  files, within 64 KiB in 1,893, within 256 KiB in all.
- **Start time.** There is no birth time (`st_birthtime` is absent on this Linux). The meta's
  mtime trails spawn (median 78 s, p90 24 min, because `finished` rewrites it). The first
  `"timestamp":"` occurs within the first 16 KiB of every file.
- **Herdr names the session.** `herdr pane list`: all 3 live Claude panes carry
  `agent_session` (`kind: id`), so the cwd fallback is rarely needed.

## Design

### 1. Data source: the sub-agents folder (shared reader)

New `crates/ofa/src/claude_session/activity/folder.rs` (`mod folder;` in `activity.rs`). It
reads one job per `agent-*.jsonl` and merges them into the parser before `finish()`.
`activity::read` therefore improves every consumer at once: the sidebar, the Claude drawer
(`window/claude_drawer/read.rs`), the phone's Dev loop activity (`remote/devloop/read.rs`)
and `ofa claude` (`claude_session/gather.rs:152`). The JSON shape of `Job`/`Activity` does
not change.

- **Pick (bounded).** One `read_dir` of `<session>/subagents`, at most
  `MAX_SUB_AGENT_ENTRIES` (4096) entries, with the same own-dir checks as `sub_agent_files`.
  The same sweep records each entry's `DirEntry::file_type` (which does not follow links) and
  mtime. A job needs **both** `agent-<id>.jsonl` and `agent-<id>.meta.json`, and both must be
  regular files in that sweep. Nothing is opened otherwise, so a FIFO or a link never reaches
  `File::open` (opening a FIFO would block the background thread).
  - Picked: the `MAX_JOB_FILES = 16` newest pairs by jsonl mtime, **plus** every pair whose
    `<id>` the parser already holds as a `Running` sub-agent (its `toolUseResult.agentId`).
    That second set is bounded by the parser's `MAX_ITEMS` (50).
  - `// shortcut:` a foreground `Agent` still running has only its `tool_use` id in the
    parser (its `agentId` arrives with the result). It is kept only while among the 16
    newest, which a running foreground agent is unless 16 others wrote after it. Upgrade:
    index metas by `toolUseId` if that shows up.
  - Other files in the folder (`*.forked-skill.json`, `*.forked-skill.marker.json`,
    `model-calls/`, `workflows/`) are not `agent-*.jsonl` and are skipped. The 4-file edit
    read (`sub_agent_files`, `MAX_SUB_AGENT_FILES`) stays separate and unchanged.
- **Per pair**, as `FolderJob { agent_id, label, teammate, finished, tool_use_id, started,
  idle_at: Option<Option<i64>>, touched }`:
  - meta: `locate::head(meta, 16 KiB)` (checked `open`, same-file check). It is parsed into a
    `#[derive(Deserialize)]` struct with only `description`, `name`, `agentType`, `taskKind`,
    `finished`, `toolUseId`.
  - **No meta, or an unreadable, oversized (cut at 16 KiB) or malformed one, means no job.**
    All 1,894 real pairs have a meta, and `claude_session/tests/activity.rs:173`
    (`a_sub_agent_file_adds_its_edits_only`) writes `agent-a1.jsonl` without one and expects
    no job. That test stays as it is. There is no label-from-id fallback.
  - label: `description`, else `name`, else `agentType`, through `clean(_, MAX_TEXT)`. A job
    the parser already holds keeps the parser's label.
  - `teammate`: `taskKind == "in_process_teammate"`.
  - teammates only: `locate::tail(jsonl, 64 KiB)`, falling back to 256 KiB when no
    conversational line parses. The last `assistant`/`user` line decides `idle_at`:
    `Some(line timestamp)` when it is `assistant` with `end_turn`/`stop_sequence`, or when
    its last `tool_use` block is `SendMessage` whose `input.message.type` is
    `"shutdown_response"` with `input.message.approve == true` (it shut down). Anything else
    is `None` (busy). No conversational line within 256 KiB also means busy, so the job turns
    `Stopped` after `STALE` and is not shown as running forever.
  - `touched`, in Unix seconds:
    - teammate: the newest of the last timestamped line in the tail it already read, and the
      meta mtime. Any timestamped line counts, `attachment` and `api-request` included. The
      jsonl mtime is not used because it says when the file was last touched, not when the
      agent last wrote a line. A copy, sync or restore refreshes it, and a busy teammate that
      died would then read as fresh for another 30 min.
    - other: the newest mtime of the jsonl and its meta. No tail is read for these.
  - `started`: the first `"timestamp":"…"` in `locate::head(jsonl, 16 KiB)`, parsed as
    RFC 3339. It is read only when the parser has no start for this job. The raw quote form
    cannot come from escaped prompt text.
  - **Forked skills** (`/code-review` and others run as a forked sub-agent): their meta has
    `name`, `description` and `finished`, but no `toolUseId` and no `taskKind`. They are
    shown, as non-teammates (`finished` → Done, else fresh/stale). The parser never makes a
    job for a `Skill` call, so they cannot be listed twice.
- **Merge** (`Parser::adopt(folder_jobs, now)`). Look the job up in the parser's `jobs` map by
  `agent_id`, then by `tool_use_id`, matching only `Kind::SubAgent` entries (a shell's id
  never matches). Update that job in place, or push a new one, so nothing is listed twice.
  `STALE = 30 min`, against `touched`:

  | Kind | Rule, first match wins |
  |---|---|
  | teammate | idle or shut down → `Done`, `ended` = that line's time; busy and fresh → `Running`, `ended` None; busy and stale → `Stopped`, `ended` = `touched` |
  | other | parser says `Failed`/`Stopped` → keep it; `finished` → `Done`, `ended` = parser's or meta mtime; parser says `Done` → keep it; fresh → `Running`; stale → `Stopped`, `ended` = `touched` |

  `started`: the parser's, else the head timestamp. The P0 name/idle logic stays for the
  lead's transcript, but a teammate's own file overrides it. A stale job's `ended` is its
  last write, so the sidebar's 10-minute filter hides it.
- **Order.** `ordered()` now sorts the running jobs by `started`, oldest first. The sort is
  stable and `None` goes last, so folder-only jobs pushed after the parser's land in start
  order. Ended jobs keep the newest-end-first order.
- **Light entry for the sidebar and phone rows:** `pub(crate) fn read_sub_agents(located) ->
  Result<Vec<Job>>`. It is the main tail plus `adopt`, without the 4 edit tails. `read()` =
  main tail + edit tails + `adopt`. `now` is `SystemTime::now()` inside both. `folder_jobs` and
  `adopt` take `now` explicitly, so tests stay deterministic.
- **Change stamp:** `pub(crate) fn stamp(transcript) -> Option<Stamp>`, with
  `#[derive(Clone, Copy, Debug, PartialEq, Eq)] struct Stamp { main_len, main_mtime, files,
  total_len, newest }`.
  - It is built from one stat of the transcript and the same bounded folder sweep over
    regular `agent-*` files: both `.jsonl` and `.meta.json`, so a `finished` rewrite counts.
    The folder's own mtime is not enough, because appends do not change it.
  - One shared pure rule, `fn unchanged(held: Option<(&Path, Stamp, Instant)>, transcript:
    &Path, stamp: Stamp, now: Instant) -> bool`, used by the desktop pass and the phone
    route. It is true only when the resolved transcript **is** the held one, the stamps are
    equal, and the last parse is younger than `FORCE = 60 s`.
  - `// shortcut: whole-session stamp; any change re-reads every picked tail. Upgrade to a
    per-file (mtime, len) cache if busy teams show up in profiles.`
- **Docs.** Update the module doc of `activity.rs` ("read from the end of its transcript" →
  plus one job per sub-agent folder pair, its state from the meta or its own tail), and the
  `claude activity` row in `docs/cli.md:148` ("the last 1 MiB of its transcript and the ends
  of its newest sub-agent transcripts" → also its 16 newest sub-agents from the session's
  `subagents/` folder, a teammate's state read from its own transcript).
- Cost of one full read: 1 MiB main tail, plus, for at most 16 pairs (more only for jobs the
  parser holds as running), a meta head of ≤ 16 KiB, a teammate tail of 64 KiB (rarely
  256 KiB) and a jsonl head of 16 KiB. A stamp costs one stat per entry.

### 2. Desktop: all agents, one background pass at a time

`crates/ofa/src/sidebar/sub_agents.rs` (414 lines, expected ~500) goes from one target to a
bounded map:

```rust
pub(crate) struct SubAgents {
    agents: HashMap<String /*pane id*/, Held>, // ≤ MAX_AGENTS, pruned to the targets
    /// Panes the user opened while `show_sub_agents_expanded` is off. Window-local and
    /// never persisted. Only a held pane can be inserted, so it stays within MAX_AGENTS.
    /// Pruned with `agents`.
    open: HashSet<String>,
    reading: bool,                             // one pass in flight per window
}
struct Held { jobs, key: ReadKey, located, read_at: Instant, parsed_at: Instant,
              shown: usize, stamp: Option<Stamp>, status: AgentStatus }
```

- **Targets** (`sub_agents_targets() -> Vec<Focus>`, no I/O). Same show gates as today
  (`show_sub_agents`, sidebar visible, agent rows drawn, selected host local and connected).
  With `show_sub_agents_all` every Claude agent of the snapshot is a target, else only the
  focused one. Focused first, then snapshot order, at most `MAX_AGENTS = 12`. `cwd_shared`
  is computed per agent as today. The row render check is a cheap predicate (gates + held
  `key` matches endpoint/boot/pane). It does not call `config::home()` per row.
- **Ask** (each 1 s tick, UI thread): while frozen (drag), nothing changes. Otherwise drop held
  entries whose pane is no longer a target or whose key no longer matches (boot, endpoint),
  remove those panes from `open` too, and repaint if rows went away. Then, unless the app is in the background or a pass is
  running, collect **every** due target into one `Vec<Ask>`. A target is due when it has no
  entry, its status changed (read at once), or `read_at` is older than
  `power::scale(BUSY = 5 s)` if it is Working or has a Running job, else
  `power::scale(IDLE = 15 s)`. Idle agents are still read, which covers a teammate woken by
  another teammate while the lead idles. Each `Ask` carries the held `located`,
  `terminal_id`, `stamp` and `parsed_at` (the transcript is `located`'s), so `unchanged`
  forces a parse at least every 60 s and a run of unchanged stamps still crosses the 30-min
  `STALE` within a minute.
- **Pass** (background executor, serial over the asks): `pane_get`, `resolve` as today (the
  cached `Located`, the `cwd_shared` refusal), then `stamp`. If `unchanged(held transcript,
  held stamp, parsed_at, resolved transcript, new stamp, now)`, the answer is `jobs: None`.
  That requires the same transcript, so a pane that resolved to another session always
  re-reads. Otherwise `read_sub_agents`. A pass over 12 unchanged agents is 12 `pane.get` calls plus stats.
- **Apply** (`Vec<Read>`): drop each read that no target owns, and drop everything mid-drag,
  as today. `jobs: None` only moves `read_at`. Repaint when any entry's jobs changed or any
  runs (elapsed time moves). `expire()` runs per entry.
- **Collapsed agents keep the same cadence.** The summary row shows running/total, which
  needs the same jobs, so nothing about polling changes. When nothing changed, an agent costs
  one `pane.get` and a stamp.

### 3. Rows

`sidebar/render/sub_agent_rows.rs`: `with_sub_agents` drops its `agent.focused` condition.
`shown(jobs, now, limit)` gets a limit: `ROWS = 4` for the focused agent, `ROWS_OTHER = 2`
for the others, the rest counted in the existing "{} more" row. The filter (running, plus
ended within 10 min), marks, colours, click and selectors are unchanged. `sub_agent_rows`
keeps its `index == selected_endpoint` check: the map is keyed by pane id, and pane ids
repeat across hosts in the Devices layout. `render.rs`,
`agent_rows.rs` and `device_tree.rs` are untouched: the hooks already wrap every agent cell,
one child per agent, so the reveal and pinned headers keep their indexes.

**Collapsed mode** (`show_sub_agents_expanded = false`):

- Under an agent that has listed jobs, one **summary row** of the sub-agent row height
  (`line_height(font)`, same indent) replaces the job rows: `▸`, a running mark coloured as a
  running job when `running > 0` (else muted), then `trf("{}/{} sub-agents", running,
  listed)`. `listed` = rows + hidden of `shown(jobs, now, usize::MAX)`, so the numbers match
  what opening it shows. No listed jobs means no summary row, as today.
- It is its own element with its own click listener (selector `sub-agents-toggle-{pane}`).
  The click calls `SubAgents::toggle(pane)`, which inserts or removes the pane in `open` and
  only acts while the pane is held. Then `cx.notify()`. The agent cell is a separate sibling,
  so its click still navigates and its listeners are untouched.
- Open: the summary row shows `▾` and the job rows follow under it, with the same per-agent
  limit (4 focused, 2 others, "{} more"). Clicking `▾` collapses it again.
- Expanded mode (the default) is exactly today's rows with no summary row.
- Why a summary row, not a chip inside the agent row: the agent row's end slot is already
  shared by the draft pencil and the favourite star. Both are absolutely positioned and
  narrow the text through `star_row_cx` (`sidebar/favorites.rs:67`,
  `sidebar/render/agent_rows.rs:199`). A third occupant would change `agent_cell` width
  math for every layout mode and configured line set. A sibling row leaves `agent_cell`,
  `agent_rows.rs`, `device_tree.rs` and the agent row's bounds unchanged.
- String: `{}/{} sub-agents\t{}/{} sub-agent` in `i18n/vi/claude.tsv`, beside `{} more`.

### 4. Settings `show_sub_agents_all` and `show_sub_agents_expanded` (both default `true`)

Both are top-level bools, like every other sidebar show/hide toggle (`show_agents`,
`show_sidebar_search`, `show_sub_agents`). Enum settings in this config live in sections
(`sidebar_style`, `status_bar`) and would need a new type, a parser and a string-valued
`Preference` arm for two states. The `show_sub_agents_` prefix keeps the three keys adjacent
in the sorted `Config`, the raw settings, the example TOML and `ofa config get`.

- `show_sub_agents_all`: on, because that is what the user asked for; focused-only stays one
  toggle away.
- `show_sub_agents_expanded`: on (expanded), as the user proposed. `false` = collapsed until
  clicked.

| File | Change |
|---|---|
| `config.rs` (989 lines, +10 → 999, must stay ≤ 1000) | two fields after `show_sub_agents`, each with a one-line doc as every `Config` field has (`/// Sub-agents under every Claude Code agent, not only the focused one.` and `/// Sub-agent rows open; when false, a summary line opens them.`), `true` in `Default`, `Option<bool>` raw fields, `unwrap_or(true)` in parse. Reword the doc of `show_sub_agents` (`config.rs:227`, "The focused Claude Code agent's sub-agents under its sidebar row.") to `/// Claude Code agents' sub-agents under their sidebar rows.` One line of headroom: if any merge pushes it over 1000, split by responsibility in the same change (CLAUDE.md), with no allowlist |
| `config/preferences.rs` | `Preference::ShowSubAgentsAll(bool)` → `(None, "show_sub_agents_all", …)`, `Preference::ShowSubAgentsExpanded(bool)` → `(None, "show_sub_agents_expanded", …)` |
| `settings_window/pages/sidebar.rs` | two rows after "Show sub-agents": `tr("Sub-agents of every agent")` / `tr("Under every Claude Code agent, not only the focused one. Needs Show sub-agents.")`, toggle `sidebar-show-sub-agents-all-toggle`; `tr("Expand sub-agents")` / `tr("Show each agent's sub-agents open. When off, a summary line opens them on click.")`, toggle `sidebar-show-sub-agents-expanded-toggle` |
| same page, existing row | description becomes `tr("Under Claude Code agents, their sub-agents and how long each ran.")` (it said "focused") |
| `i18n/vi/settings.tsv` | `Sub-agents of every agent\tSub-agent của mọi agent`; `\tDưới mọi agent Claude Code, không chỉ agent đang chọn. Cần bật Hiện sub-agent.`; `Expand sub-agents\tMở sẵn sub-agent`; `\tHiện sẵn sub-agent của mỗi agent. Khi tắt, một dòng tóm tắt sẽ mở chúng khi bấm.`; replace the old "focused" key with `Under Claude Code agents, …\tDưới các agent Claude Code: sub-agent của chúng và thời gian mỗi cái đã chạy.` |
| `config-gpui.example.toml`, `crates/ofa/README.md:696` | both keys, and "focused" reworded |

CLI: `ofa config set show_sub_agents_all false` and `ofa config set show_sub_agents_expanded
false` work through the generic `config` command. No `docs/cli.md` row, no skill change.
Opening or closing one agent's rows is window state, not a setting, so it gets no command.

### 5. Phone

- **One gated request, not N.** New `POST /api/claude/sub_agents` with body
  `{"panes": [..]}`. A `GET` on it answers 405. Ids are deduplicated, empty ones or ids over
  128 characters are dropped, and at most 16 are kept. It goes behind the same `secret_gate`
  as `/api/claude/activity`, so a wrong secret costs one lock-out strike per poll, not one per
  agent. The labels stay behind the secret gate (the overview feed is token-only, so the rows
  do not go there).
  - `remote/devloop.rs` (955 lines, +~13): the route (POST, and 405 for GET),
    `Call::ClaudeSubAgents { panes }`, and a line in the module doc's route list.
  - `remote/devloop/read.rs`: the handler. `Op::Attachable` as `claude_activity` does. It
    needs only a frontmost window with a focused pane of any kind and a socket for the
    selected endpoint (`remote/screen.rs:601`), so a focused shell pane still works; 409
    otherwise.
  - Per pane: `pane_get`. A pane whose `info["agent"]` is not `"claude"` gets `[]` before any
    file is touched. Then `sidebar::resolve(info, None, None, roots, shared)` (`sidebar.rs`
    keeps `mod sub_agents` private and adds one `pub(crate) use sub_agents::resolve;`), where
    `shared` = another requested pane has the same cwd. Then `stamp`, and
    `activity::read_sub_agents` unless the cache below says the pane is unchanged. A failing
    pane gets `[]` and does not fail the request.
  - Answer `{"agents": [{"pane_id", "sub_agents"}]}`, where each list holds only what the
    phone can show: running jobs and jobs ended within 10 min. It uses the same filter as the
    desktop's `shown`, with no row limit.
  - **Stamp cache**: a module-level `Mutex` holding at most 16 entries, keyed by `pane_id`, each
    `{ terminal_id, transcript, stamp, parsed_at, jobs }`. The oldest `parsed_at` is evicted
    first. An entry is used only when `terminal_id` matches and `unchanged(...)` holds (same
    transcript, same stamp, younger than 60 s), so a reused pane id or a resumed session
    re-reads. The lock is held only to look up and store, never across file reads.
  - `autopilot/phone.rs`: an additive `"kind": agent.agent.as_deref().map(short)` on each
    agent, through `short()` like the other strings. An older phone ignores it.
- **Android** (`remote/SubAgentRows.kt` and its callers):
  - `Agent.kind: String? = null`, parsed in `Models.kt`. Only `kind == "claude"` is asked
    for. An older OFA (no `kind`) shows no rows; both are built together.
  - `Api.claudeSubAgents(panes, secret): Map<String, List<ActivityJob>>`, using the existing
    job parser.
  - Pure `subAgentPanes(agents, hosts, all): List<String>`: `kind == "claude"` agents that pass
    `subAgentsHost`, the focused one first, all of them when `all`, at most 16. Rows look up
    jobs only for agents in that list, so an agent on another host never shows a row read for
    a same-named pane.
  - The polling moves out of each row into one list-level `rememberSubAgents(...)` in
    `AgentsTab`. It keeps the `LaunchedEffect` + `repeatOnLifecycle(RESUMED)` pattern.
    - It is keyed only by server, token, secret and the **pane set**. A status change does not
      restart it.
    - Statuses feed a `snapshotFlow { statuses }` collected into a conflated channel. A change
      only cuts the current wait short, so it reads at once without cancelling a request in
      flight.
    - It reads every 5 s while a listed agent works or a job runs, else every 30 s. Polling no
      longer stops when idle.
  - Failures: `stopsPolling` is true only for 401/403. Those keep the server-wide
    `SubAgentStops` key, and the per-pane set goes. A 404 (an older OFA without the route) and
    any other failure hide the rows and retry after `RETRY_MS` (30 s).
  - `SubAgentRows(jobs, atSec, max)` becomes a pure renderer: `max` = 4 for the focused agent,
    2 for the others, through `shownSubAgents(jobs, now, max)`.
  - Setting: `AppFeature.SubAgentsAll("sub_agents_all", R.string.sub_agents_all_feature)`,
    added after `SubAgents` (chip order is shown to users), a `FeatureHue.Agents` arm in
    `FeatureHue.kt`, and strings "Sub-agents of every agent" / "Sub-agent của mọi agent".
    Hiding the chip means focused only. `DeskActions.subAgents` becomes
    `suspend (List<String>, String?) -> Map<String, List<ActivityJob>>`, a one-line change in
    `Home.kt`.
  - Collapsed mode: `AppFeature.SubAgentsExpanded("sub_agents_expanded",
    R.string.sub_agents_expanded_feature)` after `SubAgentsAll`, a `FeatureHue.Agents` arm,
    and strings "Expand sub-agents" / "Mở sẵn sub-agent". Hiding the chip means collapsed.
    - When collapsed, `SubAgentRows` draws one summary `Row`: `▸`/`▾`, the running mark, and
      `stringResource(R.string.sub_agents_summary, running, listed)` ("%1$d/%2$d sub-agents" /
      "%1$d/%2$d sub-agent").
    - The row is `clickable` with `Modifier.minimumInteractiveComponentSize()` (48 dp touch
      target) and `Role.Button`, with an `onClickLabel` for TalkBack. Tapping toggles the job
      rows under it (same `max`).
    - Open panes live in the list-level state as a `mutableStateSetOf<String>()` beside the
      poller. That state is not saved and is pruned to the panes polled, so it is bounded by
      16. `AgentRow`'s own tap is untouched.
    - Pure `subAgentsSummary(jobs, nowSec): Pair<Int, Int>` (running, listed), using the same
      filter as `shownSubAgents`.

### Risks

- **Wrong "running".** A sub-agent that dies mid-tool shows Running for up to 30 min, then
  Stopped and hidden. A real tool silent for over 30 min (none seen, max 18 min) would show
  Stopped until its next write. A quota wait reads as Running and then Stopped, and comes back
  when it resumes. Older Claude Code (< 2.1.303) non-teammates rely on the lead's tail or
  staleness.
- **Cost.** Desktop: at most 12 agents, one serial pass per tick, stats only when nothing
  changed, a full read on change or every 60 s per agent. The phone route does a full
  `read_sub_agents` per listed pane per poll (≤ 16 × ~2 MiB, page cache), only while the
  Agents tab is resumed. The phone route re-reads a pane only on a stamp change or every
  60 s (≤ 16-entry cache).
- **Clutter.** 12 agents × 3 rows. The 2-row cap for others and the 10-minute filter bound
  it, the "all" toggle turns it off, and collapsed mode brings it to one line per agent.
- **Collapsed state lost.** A reconnect, host switch or pane change forgets which agents were
  opened (window-local, not persisted). This is intended: it is cheap and bounded.
- **Wrong session.** The desktop keeps `cwd_shared` over the whole snapshot. The phone route
  only compares the panes in one request, so in focused-only mode it never refuses a
  folder guess (as `/api/claude/activity` today). Herdr names the session in practice.
- **File limits.** `config.rs` 989 → 999 (1 line of headroom); `devloop.rs` 955 → ~965; `activity.rs` 625 → ~650 (new
  logic in `activity/folder.rs`); `sub_agents.rs` → ~500. `render.rs` (987) is untouched.
- **Merge hotspots.** `config.rs`, `preferences.rs`, `settings.tsv`, `AppFeature`: additions
  in sorted or append positions, tests in new topic files.
- **Special files.** A FIFO, socket or link named `agent-*.jsonl`/`.meta.json` in the folder
  would block or redirect `File::open`. Only entries that the sweep's `file_type` (no link
  following) reports as regular files are opened, and only through `locate::open`'s
  same-file check.
- **The 16-newest cut.** An agent the parser does not know as running, quiet for longer than
  16 newer writers, drops off the list. Agents the parser holds as running are always kept;
  a running foreground `Agent` known only by its `tool_use` id is the `shortcut:` above.
- **No meta, no row.** Every pair seen so far has a meta. A Claude Code version that stops
  writing them would show no folder jobs, and only the lead-tail jobs would remain (today's
  behaviour).
- **Phone cache.** It is a process-wide static of at most 16 entries, so two phones polling
  different panes evict each other's entries. The worst case is a re-read, never a wrong
  answer, because the terminal, transcript and stamp must all match.
- **Older OFA and new phone.** A 404 every 30 s while the Agents tab is open, and no rows.
- **Older phone and new OFA.** Unchanged: it keeps calling `/api/claude/activity` for the
  focused pane.
- **Interrupted teammate.** A teammate the user interrupts (its last line is the user text
  `[Request interrupted…]`) reads as busy. It shows Running for up to 30 min, then Stopped.
- **Older sessions in the drawer.** The drawer and `ofa claude` now list pre-2.1.303
  non-teammates (no `finished`) as Running until 30 min after their last write, then
  Stopped. Only the newest 16 pairs are picked, so this is bounded.
- **Platforms.** No `cfg` gate. `SystemTime` mtimes behave the same on Linux and macOS;
  Windows is unproven, as for the drawer.

## Testing

Desktop, in new topic files:
- `claude_session/tests/folder_jobs.rs` (temp session + `subagents/`). Stale teammate cases
  are built from old line timestamps in the fixture lines. Non-teammate and meta cases set
  mtimes with `File::set_modified`. Cases: teammate idle → Done with the idle time; a teammate whose last block
  is an approved `shutdown_response` `SendMessage` → Done (a rejected one → busy); teammate busy (`tool_use`,
  user text, user `tool_result`) with recent line timestamps → Running; busy with old line
  timestamps → Stopped with `ended` = the last line's time; a teammate whose jsonl mtime is
  fresh but whose last line is old → Stopped; non-teammate `finished` → Done; unfinished fresh → Running, stale → Stopped;
  parser `Failed` kept over `finished`; a main-tail job with the same `agentId` or
  `toolUseId` is merged, not duplicated; **regression**: 20 teammates spawned before 1 MiB of
  filler in the main transcript → the 16 newest listed; cap 16 newest; oversized or
  malformed meta → no job; a symlinked entry is skipped; the 64 → 256 KiB
  fallback; a teammate with no conversational line in 256 KiB → busy → Stopped after `STALE`;
  `started` from the head when the parser has none; a merged job keeps the parser's label;
  `ordered` puts running jobs in `started` order with `None` last (stable); a jsonl without
  a meta → no job (the existing `a_sub_agent_file_adds_its_edits_only` stays green
  unchanged); a FIFO named `agent-x.meta.json` (unix test) is skipped without blocking; a
  forked-skill pair (meta with `finished`, no `toolUseId`/`taskKind`, plus the
  `.forked-skill*.json` sidecars) → one Done job and no job from the sidecars; a pair outside
  the 16 newest whose id the parser holds as Running is still picked. `unchanged`: false for
  another transcript with an equal stamp, false after 60 s, true otherwise. `stamp`: equal when unchanged;
  differs on append to a jsonl, on a meta rewrite, on a new file.
- Existing `claude_session/tests/{activity,sub_agents}.rs`, `window/claude_drawer/tests/activity.rs`,
  `remote/tests/api.rs`, `control/client/claude/tests/activity.rs` stay green (shape unchanged).
- `config/tests/sub_agents_all.rs`, `settings_window/controls/tests/sub_agents_all.rs`: for
  both keys, default true, parse false, the Preference key, and the toggle asks the negation.
- `sidebar/tests/sub_agents_all.rs` (existing `sidebar/tests/sub_agents.rs` adapted to the
  map API): targets all vs focused per setting, focused first, cap 12; every due target in
  one pass; busy 5 s vs idle 15 s; a status change is due at once; a removed pane is pruned
  with a repaint; an unchanged stamp gives `jobs: None` and no repaint; a forced parse after 60 s;
  a pane that resolves to a new transcript with an equal stamp re-reads; `shown(jobs, now, limit)` limits and counts;
  a read for a pane no longer targeted is dropped; drag freeze kept. `toggle`: opens and
  closes a held pane; is ignored for a pane not held; the pane leaves `open` when it is pruned
  (gone from the targets, new boot, other endpoint); `open.len()` ≤ `agents.len()`.
  `summary(jobs, now)` = (running, listed) with the same filter as `shown`.
- `sidebar/tests/sub_agent_rows.rs` (layout): a non-focused agent with 5 jobs → 2 rows plus
  "3 more"; focused → 4; "all" off → only the focused agent's rows; the reveal still lands
  on the focused row, including when a non-focused agent with rows sits above the focused one
  (its rows push the focused row down). Collapsed: an agent with jobs shows only `sub-agents-toggle-{pane}` and
  no `sub-agent-*`; clicking the toggle shows its rows under it (4 focused, 2 others) and
  clicking again hides them; no jobs listed → no toggle; the agent row's bounds (origin and
  height) are the same expanded, collapsed and opened, and equal a neighbour's; clicking the
  agent row still navigates and does not toggle.
- `remote/tests/sub_agents.rs`: route needs the secret (403, one strike); GET → 405;
  duplicate ids answered once; > 16 panes truncated; a bad pane → `[]` beside good ones; a
  non-Claude pane → `[]` without a file read; only running and ≤ 10-min-ended jobs returned;
  cache hit when unchanged, miss on a new `terminal_id`, a new transcript or after 60 s;
  the cache never holds more than 16 entries. `kind` present and `short()`-clipped in the
  phone agent JSON (`autopilot/tests/phone_agents.rs`).

Android: `SubAgentRowsTest.kt` (`subAgentPanes` kind (only `"claude"`, `null` excluded)/host/all/cap/order, `shownSubAgents`
with `max`, `subAgentsSummary`, `stopsPolling` true only for 401/403 (404 and 5xx retry),
server-only `SubAgentStops`, rows looked up only for panes in `subAgentPanes`), plus a parse
test for the `agents` answer and `kind`. `ComputerTabsTest` already checks key uniqueness
for the two new `AppFeature` entries.

Gates: `just format`, `just ci`; Android `cd android && ./gradlew :app:testDebugUnitTest
:app:assembleDebug`. Manual: a lead with several teammates and background `Agent`s, an idle
lead whose teammate is messaged by another teammate, both toggles on and off on both devices,
collapsed mode (open, close, focus another agent, reconnect), TalkBack on the phone's
summary row,
a narrow sidebar, a wrong secret once on the phone (one strike, polling stops).

## Open questions (each with a default)

1. `STALE` = 30 min? Default yes. The longest silent tool seen was 18 min.
2. Rows per non-focused agent: 2? Default yes (the focused agent keeps 4).
3. Phone setting: a phone-local chip (`AppFeature.SubAgentsAll`), or follow the computer's
   `show_sub_agents_all`? Default phone-local, like the existing `SubAgents` chip.
4. The local host's agents while a remote host is selected (Devices layout)? Default not
   shown, as today. Only the selected local host is read.
5. Nested sub-agents (`parentAgentId`) listed flat under the lead? Default yes.
6. A teammate's elapsed time: since its first spawn (as today), not since its current turn?
   Default yes.
7. Phone and an older OFA without the new route (or without `kind`): hide rows, retry the
   404 every 30 s, no per-pane fallback? Default yes. Both are built together.
8. Collapsed mode: a summary line under the agent rather than a chip inside the agent row?
   Default the summary line. The row's end slot is taken by the pencil and the star, and
   sharing it would change `agent_cell`'s width for every layout. A chip could come later as
   its own change.
9. In expanded mode, also show a summary line so one agent can be collapsed? Default no:
   expanded mode stays exactly as shipped.
10. Should the focused agent open automatically in collapsed mode? Default no: every agent
    starts collapsed, as the option says.

## Phases

Base: record `git rev-parse HEAD` per task when handed out. Agents do not commit. Routing
follows CLAUDE.md: untrusted file parsing, background I/O and an auth-gated route are opus;
pattern work is sonnet.

| Task | Files | Work | Done when | Worker | Reviewer |
|---|---|---|---|---|---|
| P0.T1 | new `claude_session/activity/folder.rs`, `claude_session/activity.rs` (`mod`, `adopt`, `read_sub_agents`, `stamp` re-export), new `claude_session/tests/folder_jobs.rs` (+ mod line) | folder jobs (meta required, FIFO-safe sweep, running ids kept), merge, `ordered` by `started`, stamp + `unchanged`, module doc and `docs/cli.md:148`; tests first | `cargo test -p ofa --locked -- claude_session claude_drawer` green; `cargo clippy -p ofa --all-targets --locked -- -D warnings`; `just check-file-size`; a throwaway uncommitted probe of `activity::read` on session `99dd9700` lists the 16 newest folder agents (plus any the parser holds running) with no duplicates, `f11-plan` Running while it works and finished teammates Done | opus high | opus high |
| P1.T1 | `config.rs`, `config/preferences.rs`, `settings_window/pages/sidebar.rs`, `i18n/vi/settings.tsv`, `config-gpui.example.toml`, `README.md`, new `config/tests/sub_agents_all.rs`, new `settings_window/controls/tests/sub_agents_all.rs` (+ mod lines) | both settings, their Preferences, two Settings rows, reworded description, vi | `cargo test -p ofa --locked -- sub_agents` green; `just check-file-size check-sorted check-i18n`; `wc -l crates/ofa/src/config.rs` ≤ 1000, checked again on the develop tip at handoff (after any rebase or merge), splitting by responsibility in this task if it is over | sonnet medium | opus medium |
| P1.T2 | `sidebar/sub_agents.rs`, `sidebar/tests/sub_agents.rs`, new `sidebar/tests/sub_agents_all.rs` (+ mod line) | map state, targets, the pass, `unchanged` skip, apply; `open` set, `toggle`, pruning; `shown(jobs, now, limit)` and `summary` (pure, used by P1.T3) | `cargo test -p ofa --locked -- sub_agents` green; clippy as above; `just check-file-size`; no new `cfg(` in the diff | opus high | opus high |
| P1.T3 | `sidebar/render/sub_agent_rows.rs`, `sidebar/tests/sub_agent_rows.rs`, `i18n/vi/claude.tsv` | rows for every target with the per-agent limit (via P1.T2's `shown`); collapsed summary row with its own click | `cargo test -p ofa --locked -- sub_agent` green, including the collapsed and bounds cases; `just check-i18n`; `just test-sidebar` when a desktop is available (else state NOT RUN) | opus medium (new click target beside the agent cell) | opus high |
| P2.T1 | `remote/devloop.rs`, `remote/devloop/read.rs`, `sidebar.rs` (one re-export), `autopilot/phone.rs`, new `remote/tests/sub_agents.rs` (+ mod line), `autopilot/tests/phone_agents.rs` | gated batch route (POST only, dedupe, 16 cap, non-Claude → `[]`, shown-filter, ≤ 16-entry stamp cache), `kind` through `short()` | `cargo test -p ofa --locked -- remote autopilot` green; clippy; `just check-file-size` | opus medium | opus high |
| P2.T2 | `android/.../remote/{SubAgentRows,AgentsTab,Home,Models,Api,ComputerTabs,FeatureHue}.kt`, `res/values{,-vi}/strings.xml`, `app/src/test/.../SubAgentRowsTest.kt` | one list-level poller keyed by pane set (status only shortens the wait), 401/403-only stops, 404 slow retry, pure renderer, both chips, collapsed summary row (48 dp, TalkBack label), `kind == "claude"` | `cd android && ./gradlew :app:testDebugUnitTest --tests '*SubAgentRows*' --tests '*ComputerTabs*' :app:assembleDebug` green | sonnet medium | opus high |
| P3 | none | `just format`; `just ci`; manual checks per Testing | `just ci` green on the final tree | main session | advisor |

Order: P0.T1 first (everything shows what it reads). P1.T1 may run beside P0. P1.T2 needs
P0.T1 (`stamp`, `read_sub_agents`) and P1.T1 (the field). P1.T3 follows P1.T2. P2.T1 needs
P0.T1. P2.T2 needs P2.T1's JSON. The `.deb` and APK are built after every feature lands
(standing rule), not here.
