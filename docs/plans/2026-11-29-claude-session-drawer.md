# Claude session drawer (like Claude Desktop's session panel)

Status: plan reviewed 2026-11-29 (advisor 2 rounds; round-2 gaps fixed)
Path: full (new reads of user files under ~/.claude, a new control command, several modules)

## Goal and scope

A right-bar drawer that shows the selected pane's Claude Code session. The user asked for this on 2026-11-29 with a
screenshot of Claude Desktop's side panel, and picked all four sections, an estimated breakdown, and a right-bar
drawer.

Sections:
1. **Environment:** Claude profile in use (claude_swap), repo, and the branch or worktree of the pane's cwd.
2. **Context:** "Used X%" with "N / limit", and a stacked colour bar. Rows:
   - Messages, System prompt + tools, MCP tools, Memory files, Skills: all estimates.
   - Autocompact buffer.
   - Free space.

   A note says the breakdown is estimated, since Claude Code's transcripts record totals, not categories.
3. **Connectors:** MCP servers for the session.
   - Config rows: user scope (`<state>` `mcpServers`), project scope (`<repo>/.mcp.json`), and local scope
     (`<state>` `projects[<cwd>].mcpServers`).
   - `<state>` is the Claude Code state file, checked on this machine on 2026-11-29:
     - Default root (no `CLAUDE_CONFIG_DIR`): `~/.claude.json`, which `usage/providers/claude.rs:94` already reads.
       The stray `~/.claude/.claude.json` is not it.
     - claude_swap profile: `.sessions/<name>/.claude.json`.

     It is parsed with a typed struct holding only server names and transport, so env, headers and account fields
     are never deserialized. `.credentials.json` and the profile's `<name>.json` are never opened.
   - Live status: `claude mcp list`, merged as a union by name. Plugin and claude.ai connectors appear only there.
   - The runner (`extensions/cli.rs:19`, which takes neither today) gains a cwd and an optional `CLAUDE_CONFIG_DIR`.
     They are set to the pane's cwd and the matched config dir (unset for the default root), so the status belongs to
     the session it is merged onto.
   - `claude mcp list` runs only when the user clicks Refresh. It is never run automatically, since it may start a
     project's servers.
4. **Changes:** the branch's PR (number, title, state, CI summary, +/- and files), with buttons to open the PR and to
   open OFA's review of the checkout.

Out of scope:
- typing `/context` into the session; the user chose estimates
- editing MCP config
- non-Claude agents (the drawer says "No Claude Code session in this pane")
- the PWA and APK

## Expected behaviour

- **Local windows only:** every read is local. In a window showing an SSH session (`pr_origin() != Local`), the
  drawer and the control command refuse with "Claude session details read this computer's files; this window shows
  another computer". This is the same refusal `open_cleanup` uses (`remote/desk.rs`).
- **Opening:** a new right-bar item "Claude session" opens the drawer. Its icon is an existing asset, picked in P2.T1
  from `assets/icons`; no new art. It is
  shown by default and follows the right-bar settings like every item. It is closed with its X, Escape, or the item
  again.
- **Following panes:** the drawer follows the focused pane. Switching to another pane changes it within one refresh.
- **No session:** if the focused pane has no Claude session (Herdr's `agent_session` is not `claude` and no transcript
  matches its cwd), the drawer shows the Environment section and "No Claude Code session in this pane".
- **Refresh:**
  - Context refreshes every 5 s while the drawer is open and the app is in the foreground (`power::foreground`),
    reading only the transcript tail.
  - Connector config rows are recomputed on pane change, with status "…". Live status comes only from Refresh:
    - one run in flight at a time
    - results are fenced by the pane and cwd they were for
    - a switch never re-runs it
  - PR comes from the existing cache (90 s).
- **Example:** a session on a 1M-window model with 136,500 tokens in its last reply and a 69,000-token first-turn
  baseline shows "Used 14% · 136.5k / 1M":
  - Messages ≈ 67.5k (total − baseline)
  - System prompt + tools ≈ 56.3k (baseline − memory − skills)
  - Memory files ≈ 8k and Skills ≈ 4.7k, from file sizes, as tokens ≈ bytes/4
  - Autocompact buffer 33k
  - Free 830.5k (window − used − buffer)

  Messages plus the three baseline rows sum to the total.
- **Control command:** `ofa claude [status] [--pane ID] [--json]` prints the same data. Without `--pane` it uses
  the caller's own pane (the `HERDR_PANE_ID` the CLI already sends). `ofa claude open` opens the drawer. Both are documented in `docs/cli.md` and the ofa-browser skill's command table (AGENTS.md Command Line).

## Design

### Model: new `claude_session.rs` (+ `claude_session/{context,connectors,memory,window_size}.rs`)

- **Session lookup:** move `session_of`, `allowed_roots` and `find` out of `remote/last_reply.rs` into
  `claude_session::locate`. `remote` keeps using them. That gives one safe path:
  - UUID validated
  - `.jsonl` regular file
  - inside the allowed roots (including claude_swap profile dirs)
  - symlink escape check

  The fallback without `agent_session` is the newest transcript in `claude_project_dir(cwd)`
  (`teleport/launch.rs:532`).
- **Profile config dir:** `locate` returns the root it matched, not only the file. claude_swap profiles each run with
  their own `CLAUDE_CONFIG_DIR` (`claude_swap/session.rs:21`, `.sessions/<name>`), which was checked on this machine
  on 2026-11-29. So the config dir is the matched `projects` root's parent. Everything under `<config>` hangs off
  it: CLAUDE.md, skills, `settings.json` and `.claude.json`. Environment shows the profile name when the root is a
  profile's.
- **Session cache:** the session is resolved once per pane change (`pane_get` off the UI thread). The 5 s tick only
  re-reads that transcript's tail.
- **Usage parse:** the transcript tail (the same 256 KiB bound) gives the last assistant, non-sidechain line's `model`
  and `usage` (input, cache_creation, cache_read, output). It also gives the first assistant line's usage of the
  session file, a bounded head read of 256 KiB.
- **Estimates, each typed and marked estimated:**
  - Baseline = the first assistant turn's `input + cache_creation + cache_read`.
  - Messages = total − baseline.
  - Memory files: the file sizes (`metadata().len()`, never reading the files) of the CLAUDE.md chain and memory
    files, divided by 4:
    - `<config>/CLAUDE.md`
    - project `CLAUDE.md` / `.claude/CLAUDE.md` up the cwd's ancestors to the repo root
    - the project memory dir's `MEMORY.md`

    Bounded to 32 files.
  - Skills: skill front matter under `<config>/skills` and `<repo>/.claude/skills`, divided by 4, using the
    `extensions::files::skills` limits.
  - System prompt + tools = baseline − memory − skills. MCP tool definitions are inside it; there is no separate MCP
    tools row, since nothing records it.
  - Every value is clamped at 0.
  - **Unusable baseline:** a resumed or compacted session, a baseline above the total, no assistant line in the head
    read, or a first line on another model. Then the context section shows one "Session so far" row for the total,
    and no split.
    - The resume and compaction markers are taken from a real resumed transcript on this machine: a summary or
      compact-boundary line, or a first entry whose `parentUuid` is set. The worker records the exact rule and a
      fixture.
- **Window size:** model ids carry no 1M marker (checked 2026-11-29: transcripts say `claude-opus-5-5`, settings have
  no flag), yet sessions here reach 565k tokens.
  - `window_size(model, used)` takes the model's default window from a table. The P1.T1 worker loads the claude-api
    skill and fills the table with sources.
  - When `used` exceeds the default, the next tier (1M) applies. The drawer keeps the largest window seen per session,
    so a compaction never drops it back.
  - If the docs say 1M is opt-in, the worker also looks for the flag in transcript line types other than assistant
    lines, and in `<state>`. A window inferred only from usage is shown as "≥".
  - Unknown model: "Used N" with no percentage.
- **Autocompact buffer:** an absolute token figure, not a fraction. The screenshot's 33k on a 1M window matches its
  Free = window − used − buffer. The figure is taken from Claude Code's documented behaviour at implementation, cited
  in a comment, and labelled as an estimate. Free = window − used − buffer, clamped at 0.
- **Connectors:** pure parsers for the three JSON scopes, bounded at 1 MiB each, with names and transport (stdio /
  http / sse) only. Never env values or headers, which may hold secrets. Merged with `extensions::load()` status by
  name.
- **Errors:** `claude_session::Error` (thiserror) with a transparent variant on the crate root `Error`.

### Window: new `window/claude_drawer.rs` (+ `claude_drawer/{cached,render,control}.rs`)

- Copy the cleanup drawer's pattern:
  - `Option<ClaudeDrawer>` on `HerdrWindow`, plus a cached `DrawerView` entity (`cleanup_drawer/cached.rs`) mounted
    in `window/render.rs` after the cleanup drawer.
  - Opening one drawer closes the other and the orchestrator popup.
- **Refresh task:** a `cx.spawn` loop like `window/construct.rs:61-90`. It runs only while the drawer is open, reads
  on the background executor, and updates the drawer only when the data changed. The focused pane's id and cwd come
  from the live snapshot. Herdr's `pane_get` runs off the UI thread, as `remote/pump.rs:297` does.
- **Render** only reads prepared state. The stacked bar and rows reuse the cleanup drawer's `bars.rs` and
  `palette.rs`. P2.T1 first moves their generic parts into a shared `window/drawer_kit/{bars,palette}.rs`: the bar
  elements, and a palette over an index, not cleanup groups. The cleanup drawer then uses them from there, so there is
  no copy.
- **Base branch:** this branch is stacked on `feat/cleanup-more-groups`, and inherits `close_cleanup_drawer -> bool`.
  Opening this drawer bails with the same flash while a root command holds the cleanup drawer.
- **Test seams:**
  - an injected `claude` runner for `mcp list`
  - an `apply(data)` method that tests call with made-up data, so no test starts a real thread or run
- **PR:** before P2.T1, confirm whether `git.tracked()` (`git.rs:178`) follows the focused pane's checkout. If it does
  not, build the `pull_request::Input` from the pane's cwd through `local_checkout`.
- **Right bar:** add `claude: Claude, "icons/sparkle.svg", trk("Claude session"), true;` to the `items!` macro in
  `config/right_bar.rs`, plus its arms in `window/right_bar.rs` (`drawer_width`, `right_bar_click`) and
  `settings_window/catalog.rs`.

### Control (AGENTS.md Command Line)

- `control/protocol/claude.rs` (`ClaudeOp { Open, Status { pane } }`), `control/server/claude.rs`,
  `cli/control/claude.rs`, with `--help`, `--json`, `--window`, bounded replies and tests for each.
- `docs/cli.md`, plus the ofa-browser skill's command table and description, since an agent may want its own context
  use.
- `PROTOCOL_VERSION`: the next free number at merge. The phone-cleanup branch also changes the wire.
- `ofa claude status` with the drawer closed does a one-shot bounded read on the background executor and replies
  after it, never from drawer state.

## Risks

- **Privacy:** the drawer shows file names and token counts, never transcript text. Connector rows never show env or
  header values. `claude mcp list` output is parsed by the existing parser only.
- **Accuracy:** only the total used is exact. The window comes from a table plus usage, and is shown as "≥" when
  inferred. Free space follows from the window. The breakdown is an estimate. Each says so.
- **Performance:**
  - All reads are bounded and off the UI thread.
  - The 5 s refresh runs only while the drawer is open and the app is in the foreground.
  - `claude mcp list` runs only on Refresh.
- **Wrong session:** prefer Herdr's `agent_session`; the cwd fallback is labelled "newest session in this folder".
- **Stacking:** this branch is stacked on `feat/cleanup-more-groups`, so it merges after it. The phone-cleanup branch
  also stacks there; the two touch different files except the protocol version.
- **File sizes:** everything new goes in new files; `window/render.rs` and `right_bar.rs` gain a few lines.

## Testing

- **Pure tests:**
  - session lookup, moved with its existing tests
  - usage parse on fixture transcripts, including sidechain lines, no assistant line, and oversized lines
  - window size by model id
  - estimate arithmetic: never negative, and Messages plus the baseline rows sum to the total
  - the unusable-baseline fallback
  - the profile config dir chosen from the matched root
  - the Local-origin refusal
  - memory and skills discovery on a temp tree with bounds
  - connector parsers on the three scopes, with secrets never surfaced
  - control protocol round trip and bounds
- **Headless GPUI:**
  - the drawer opens and closes, and only one drawer is open at a time
  - it follows a pane change
  - the no-session state
  - render reads prepared state only
- **Gates:** `just format`, `just ci`, `just lint-linux`.
- **Native QA:** a real session on a 1M model, switching panes, a pane without Claude, MCP refresh, light and dark,
  and a narrow window.

## Open questions

- None blocking.
  - The window table and the autocompact figure are filled from Claude docs at implementation, with citations.
  - The icon is an existing asset.

## Phases

| Id | Files | Work | Critical | Worker | Reviewer |
|---|---|---|---|---|---|
| P1.T1 | claude_session.rs + submodules, moved lookup from remote/last_reply.rs, tests | model, lookup, estimates, connectors | yes (reads user files, moves a safety check) | opus high | opus high + advisor |
| P1.T2 | control/{protocol,server}/claude.rs, cli/control/claude.rs, docs/cli.md, skill | control command over P1.T1 | no | sonnet medium | opus medium |
| P2.T1 | window/claude_drawer.rs + submodules, right_bar items, catalog, render.rs mount, i18n, tests | drawer UI and refresh task | no | opus medium | opus high |

P1.T2 and P2.T1 both follow P1.T1, and touch different files, so they can run in parallel.

## Carried from the P1.T1 review (2026-11-29) into P2.T1

- Config folder, decided in this order:
  1. the pane's launch record: OFA's `DispatchRequest.config_dir` (`orchestrator/actions.rs:848`), recorded per pane
     for agents OFA starts;
  2. the path hint from `Session::Path` (done in P1.T1);
  3. Linux only, approved by the user on 2026-11-30: `CLAUDE_CONFIG_DIR` read from the pane's claude process
     (`/proc/<pid>/environ`). Only that one variable is kept, the read is bounded, and the value is matched against
     the canonical parents of the roots;
  4. otherwise, while `located.ambiguous`: show "Profile: unknown (shared projects folder)". Never present
     `~/.claude.json` scopes as this session's, never run `claude mcp list` with `ConfigEnv::Default`, and show
     project-scope rows only, saying why.
- A per-session "compaction seen" flag, so a compaction that scrolls out of the tail keeps the split off.
- Check the `projects[<cwd>]` key format against a real state file, reading keys only (trailing slash, symlinked cwd,
  repo-root keys).
- Remove the temporary `expect(dead_code)` on `claude_session` and `mcp_list_text_at` once wired.
