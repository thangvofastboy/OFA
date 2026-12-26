# Agents grid on PC and phone (revision 2)

Status: plan reviewed 2026-12-26 (revision 2 answers the opus review; P0 done, §8a). Path: full.

## 1. Request

Show the running agents as a grid on the PC and the phone; click/tap opens that agent full size;
Back returns to the grid.

## 2. What the code allows (checked)

- Live cells cover the focused tab only (`crates/herdr-protocol/src/wire.rs:537-567`); no per-pane
  subscription. `AttachTerminal` resizes and is shared by all phones; `ObserveTerminal` sends raw VT
  bytes. Out of scope for v1.
- Herdr's `pane.read` reads a non-focused pane without moving focus (`herdr pane read w2Q:p1 --source
  visible --lines 6`; pane stayed `focused:false`). Asking past the screen can pull history from an
  idle agent (intrusive). Rows padded to pane width. `pane list`/`pane get` return `revision` and
  `scroll.viewport_rows`; `ClientShellPane` (`wire.rs:408-417`) has no size.
- `attachable()` (`remote/screen.rs:601-619`) only describes the frontmost window's selected endpoint
  and focused pane. Pane ids repeat across hosts; `desk.rs` resolves with `endpoint_for(view,
  host_id, Repeated::{PreferSelected|Refuse}, ..)` and `single_match` (`remote/desk.rs:105-182`).
- Phone: opening an agent calls `api.focus(paneId)` (moves PC focus); `last-reply`/`chat` read up to
  1 MiB each; `prompt` refuses non-focused panes; `terminal_gate` locks out after 10 failures in
  60 s (`api.rs:873-879`, `lockout.rs:13-14`).
- Patterns: PC refresh `window/claude_drawer.rs:578` (one sequential job per tick,
  `power::foreground()`, `power::scale`); tool tab `devices_overview.rs` (`Location::Devices`,
  per-tab `Page` with focus and `ScrollHandle`, `ofa devices`); `navigate_endpoint`
  (`sidebar/render/agent_rows.rs:237`); `sidebar/agents.rs::panel_agents`; phone
  `repeatOnLifecycle(RESUMED)` (`Home.kt:308`), `DeskActions.openAgent`; route from the `_` arm
  `tasks::route`/`devloop::route` (`api.rs:747-753`) backed by `Backend::tasks` + `Op::Tasks`
  (`pump.rs:373-385`).
- Near the limit: `pump.rs` 992, `error.rs` 984, `api.rs` 939, `controls.rs` 924,
  `window/render.rs` 922, `Home.kt` 1,335 (Kotlin, keep growth minimal).

## 3. Goals / non-goals

Goals: PC "Agents" tab with a grid of every agent the sidebar lists (all workspaces and hosts):
status, name, place, last screen lines. Click opens the pane; the grid shortcut or the tab returns
at the same scroll with the opened agent selected. Phone: Grid view in the Agents tab; tap opens
Terminal; system Back returns at the same scroll. Only on-screen tiles refresh, low rate, nothing in
background, idle agents not re-read unless their state changes.

Non-goals (v1): live/coloured cells, typing into tiles, previews on SSH/WSL/relay endpoints
(status-only with reason), any Herdr change, SSE part, phone command opening the PC grid.

## 4. Behaviour

1. PC open: Ctrl+Alt+G (Linux/Windows) / Cmd+Alt+G (macOS) (checked free in
   `controls/shortcuts/*.rs`; Ctrl+Shift+G stays FindNext), View menu, palette, or `ofa grid`
   opens or brings back an "Agents" tab in the focused workspace, unless an agent was just opened
   from a grid (3). A Herdr custom command on the same chord is listed as shadowed. Tiles: status dot, name,
   `workspace › tab`, host when several, up to ~14 trimmed lines; blocked agents get the accent
   border.
2. PC click: the tab remembers the selected pane and its origin (endpoint, workspace, tab id), then
   `navigate_endpoint(endpoint, Pane)`.
3. PC back: click the Agents tab (same workspace) or press the shortcut anywhere: the first press
   after a tile was opened goes to the remembered origin's workspace and `show_browser_tab(id)`,
   and the page takes the keyboard once drawn; the origin is used once, so a later press, or one
   whose origin tab is gone, opens or focuses the focused workspace's grid. Scroll kept by the
   `Page` (moved only when the selected tile fell out of view), opened pane selected. Herdr's
   `travel` untouched.
4. PC keys when the page has focus (restored after menus/popups): arrows, Enter, Home/End; Escape
   nothing special (as Devices).
5. Phone: List/Grid toggle (persisted, default List). Tap → `openAgent`; Terminal opens once focus
   succeeds; Back → Agents > Grid at the same scroll.
6. No preview (older OFA 404, other host, non-standard socket name, missing/wrong secret 401/403 →
   poller stops): status and name with a one-line reason.

## 5. Design

### 5.1 Shared core `crates/ofa/src/agent_peek/` (new)

- `api.rs`: move `api_socket` and `pane_attach::api` here as `pub(crate) fn call(api_socket, method,
  params, deadline) -> Result<Value, Error>`. Typed `Error` (thiserror): `NoSocket`, `Io`, `Decode`,
  `Daemon { code, message }` (honours the JSON-RPC `error` object), `Deadline`; mapped to tile reasons
  `gone`/`unsupported`/`unavailable`. `pane_attach.rs` calls it. Root `Error` gets one
  `#[error(transparent)] AgentPeek(..)` line.
- `read.rs`: `read(api_socket, pane_id, deadline) -> Result<Peek>`: `pane.read {pane_id,
  source:"visible", format:"text"}`, no `lines` (P0, §8a). Blocking, off the UI thread only.
- `clip.rs` (pure): trim pad/blanks, remove control characters (as `untrusted()`/`last_reply`), drop a
  trailing box-drawing block (Claude's input box), last N <= 16 non-empty rows, cut at char
  boundaries, 2 KiB per pane counted in bytes. `Peek { rev (hash of clipped rows), rows }`.
- `cache.rs`: key `(endpoint_id, boot_id, pane_id)`, TTL 2 s, max 64, oldest evicted, stale boot ids
  dropped, mutex never held across I/O.
- `due.rs` (mirrored in Kotlin): Working/Blocked every 3 s (PC) / 4 s (phone); Idle/Done/Unknown on
  first sight, on `state_change_seq` change, and once more 1.5 s after a change to Idle/Done.

### 5.2 PC: `Location::Agents` tab modelled on `devices_overview.rs`

- `crates/ofa/src/agents_grid/`: `mod.rs` (`open_agents_grid`, `ensure_page`, `poll_agents_grid`
  each window tick; `Page { focus, scroll, selected, order, origin }`; window state `AgentsGrid {
  pages, peeks, job }`, one sorted field in `HerdrWindow`); `layout.rs` (pure: columns from width,
  min tile 340 px, gap 8; tile height from line height; visible range + one overscan row);
  `order.rs` (stable while shown, from a `pub(crate)` wrapper over `panel_agents`; new appended, gone
  removed, no reorder on status; rebuilt when shown again keeping the selected pane in view);
  `view.rs` (prepared `SharedString` rows, terminal font ~85%); `refresh.rs` (one job like
  `claude_refresh_task`: each 3 s tick (power-scaled), only while an Agents page is visible and the
  app is in front, the UI thread collects <= 16 due visible tiles with `(endpoint_id, boot_id,
  api_socket | Remote)`; background reads one after another under a 2.5 s total deadline, leftovers
  next tick, stop at the first connect failure per endpoint; results fenced by connection generation
  and boot id).
- Wiring: `browser/location.rs` `Location::Agents`; every `Location::Devices` match arm gets an
  `Agents` arm (`browser/{native,closed}.rs`, `browser/view/render.rs`, `window/render.rs` one line,
  `control/server/tabs*.rs`); Windows `live_pages`/native pages treat it like Devices (no webview);
  `controls.rs` one `CommandInfo`; `controls/shortcuts/{linux,windows,macos}.rs`;
  `controls/icon.rs`; `menus.rs`; `window/commands.rs`. Split any file that would cross 1,000.
- Coverage: only standard local client sockets (`*-client.sock` → `*.sock`) get previews. v2: if
  `pane.read` is in `welcome.methods`, `Method::PaneRead` in `herdr-client/src/method.rs` (keep-sorted)
  with an inbox like `scrollback::Inbox` (non-blocking, covers SSH).

### 5.3 Phone route `POST /api/agents/peek`

- Request `{panes:[{host_id?, pane_id, known?}]}`, max 12, `herdr_pane_id`/`optional_host_id`
  checked; GET → 405; behind `terminal_gate`.
- `remote/peek.rs` (new), reached from the `_` arm (`if let Some(r) = super::peek::route(self,
  request, now)`).
- Resolve on the UI thread via pump `Op::Peek`: `endpoint_for(view, host_id, Repeated::Refuse, |s|
  s.agents.iter().any(|a| a.pane_id == id))` (listed agents only; ambiguous ids refused) →
  `(endpoint_id, boot_id, LocalSocket(path) | Remote)`.
- HTTP thread: one 2.5 s deadline per request (rest `deferred`); stop at the first connect failure
  per endpoint (rest `unavailable`); shared cache.
- Reply `{panes:[{host_id?, pane_id, rev, rows | unchanged | deferred |
  unavailable:"remote_host|no_socket|gone|ambiguous|unsupported"}]}`; 2 KiB per pane, 24 KiB total
  (rest `deferred`).
- Pump: one narrow `Backend::peek_targets(&self, entries) -> Result<Vec<Target>, Failure>` default
  `Err(Unavailable)` (mirrors `Backend::tasks`); impl delegates to `remote/pump/peek.rs`. T2 first
  moves `Op`/`Answer` and dispatch into `remote/pump/ops.rs` (no behaviour change). No I/O on the UI
  thread. Additive route; older OFA → 404 → status-only.

### 5.4 Phone UI

- `AgentGrid.kt` (new): `AgentGrid`, `AgentTile` (card, `statusColor` dot, `chipLabel`, monospace
  9 sp, <= 8 rows), `PeekPoller` inside `repeatOnLifecycle(RESUMED)`, running only while the grid is
  on screen (tab Agents, view Grid, no overlay: Browser, Changes, Cleanup, PC Control, DevLoop, Keys;
  wide mode while the list column shows); visible items via `snapshotFlow`, 300 ms after scroll
  stops, due policy, `host_id` + `known`; skip offline/nothing due; 404 → stop for the session;
  401/403 → stop until the secret changes (never feeds the lockout); map pruned to listed agents.
- `Api.kt`: `suspend fun peek(entries, secret): PeekResult` (`Ok | Old | Denied`), parsed on
  `Dispatchers.Default`.
- `AgentFilter.kt`/`TermLook.kt`: `AgentView { List, Grid }`, key `agents_view`.
- `AgentsTab.kt`: toggle; Grid with filter and sort, stable order while shown.
- `Home.kt` (<= ~12 lines; logic in a `GridReturn` holder in `AgentGrid.kt`): saveable
  `LazyGridState`; `openedFromGrid` set only after `api.focus` succeeds from a grid tap, never in wide
  mode; cleared by `LaunchedEffect(tab)` on other tab changes; `BackHandler(enabled = !zen && !wide &&
  tab == TERMINAL_TAB && openedFromGrid)` declared after the zen handler (`Home.kt:551`).

## 6. Bounds

PC: <= 16 reads per 3 s tick, 2.5 s total deadline, sequential, only while visible and in front;
memory <= 64 x 2 KiB. Phone: <= 1 request / 4 s while the grid is on screen, <= 12 panes, typical
< 2 KB, max 24 KiB. Server: per-request deadline; shared 2 s cache.

## 7. CLI, i18n, changelog

- `ofa grid [open]` (`--json`, `--window`); closing is `ofa tab close ID`. `control/protocol/tabs.rs`
  next to `Devices`, `control/server/tabs/arrive.rs`, `control/client/{tabs,help}.rs` + tests,
  `docs/cli.md`. Not in the skill table.
- PC (`i18n/vi/window.tsv`): Agents → Agent; Agents Grid → Lưới agent; No agents running → Chưa có
  agent nào chạy; Preview not available on this host → Máy này không xem trước được; Waiting for
  output → Đang chờ output.
- Phone (en/vi): `agents_view_list` Danh sách; `agents_view_grid` Lưới; `peek_needs_secret` Cần mã
  terminal để xem trước; `peek_remote_host` Agent ở máy khác, chỉ xem trạng thái; `peek_old_ofa`
  Cập nhật OFA trên máy tính để xem trước.
- Subjects: `feat(window): …`, `feat(android): …`.

## 8. P0 spike: exit criteria

Against a daemon started through `crates/test-support/sandbox.rs` (ignored test or scratch run),
never the user's daemon:

1. Does `pane.read {source:"visible"}` without `lines` return exactly the viewport rows? Yes → drop
   `lines`; no → `lines = viewport_rows` from one `pane.list` per endpoint per tick, cached with the
   revision.
2. Exact `PaneReadParams`/`PaneReadResult` fields and the error shape for an unknown pane.
3. Neither variant scrolls or restores a TUI viewport (revision and scroll metrics before/after on an
   alternate-screen app).
4. Is `pane.read` in `welcome.methods`?
5. Latency over 20 reads on a 200x60 pane.

Done when 1-4 are written into this plan.

## 8a. P0 results (2026-12-26)

Scratch run, herdr 0.9.5, private sandbox (same environment as `sandbox.rs`), API socket
`a.sock`, then a client attached in a 230x62 pty. Framing: one JSON object plus `\n` each way.

1. **No `lines` = the viewport.** `text` has at most `scroll.viewport_rows` rows and ends with
   `\n`. Trailing blank rows are trimmed (a fresh shell returns `"LIVE>\n"`). Full panes returned
   exactly the viewport (29/29, `less` 28/28, zoomed 59/59). `lines` > viewport is clamped to the
   viewport; `lines` < viewport returns the last N rows with `truncated: true`. So drop `lines`.
   `visible` follows the pane's scroll position: scrolled up by 15, it returned the scrolled
   rows, not the bottom ones.
   With no client attached (headless) a 40-row pane also returned 40 rows.
2. Request. A missing `source` was rejected live; the rest is from `herdr api schema --json`:
   `pane_id` required, optional `format` `"text"`|`"ansi"` (default `"text"`), `lines` uint or
   null, `strip_ansi` (default true).

   ```json
   {"id":"ofa:peek","method":"pane.read","params":{"pane_id":"w1:p1","source":"visible","format":"text"}}
   ```

   Response (`text` shortened):

   ```json
   {"id":"ofa:peek","result":{"type":"pane_read","read":{"pane_id":"w1:p1","workspace_id":"w1","tab_id":"w1:t1","source":"visible","format":"text","text":"473\n474\n...","revision":0,"truncated":false}}}
   ```

   The text is at `result.read.text`. Errors:

   ```json
   {"id":"ofa:peek","error":{"code":"pane_not_found","message":"pane w9:p9 not found"}}
   {"id":"ofa:peek","error":{"code":"invalid_request","message":"invalid request: missing field `source` at line 1 column 73"}}
   ```

   An unknown method is also `invalid_request` (message ``invalid request: unknown variant
   `pane.nope`, expected one of ...``). Map `pane_not_found` to `gone`, and `invalid_request` on a
   request OFA built itself to `unsupported`, without matching the message.
3. **No variant scrolled or restored anything.** No `lines`, `lines` = viewport, viewport + 100
   and 5 left `pane.get`'s `scroll` and `focused` unchanged. On the scrolled-up `seq` pane the
   offset stayed 15 and the three unclamped variants returned the same first row and row count.
   The non-focused `less` pane (alternate screen) has `max_offset_from_bottom` 0, so a restore
   could not be observed there; its reads returned the same rows each time.
   `revision` was 0 for the whole run, through output, split and zoom, so it is no evidence here
   and must not be used to detect changes (`Peek.rev` as a hash of the clipped rows stands).
4. **`pane.read` is not in `welcome.methods`.** The sandboxed live test
   `daemon_completion_status_live` printed a welcome with 40 methods; its `pane.*` entries are
   clear, close, copy_motion, copy_search, edit_scrollback, focus, focus_direction, input.set,
   link.activate, link.resolve, rename, resize, scroll, selection.read, split, swap, zoom. So the
   §5.2 v2 route over the client connection (and SSH previews) is not available with 0.9.5.
5. **Latency**, 20 reads, connect + request + reply, zoomed pane (tab area 204x61,
   `viewport_rows` 59, filled with 190-column lines): min 1.2 ms, median 1.4 ms, max 1.6 ms
   (idle local daemon).

Not tried: `vim`/`htop`, wide or combining characters, `format:"ansi"`, a loaded daemon.
This settles the §5.2 "v2" condition and §12.1 (not available on 0.9.5) and the P0 items in §14.

## 9. Risks

Reading past the viewport (P0 1 and 3 + a test). Box-drawing trim is a heuristic (only preview
quality). Phone tap moves PC focus (existing; release note). PC previews local-only until v2.
`pump.rs` split in T2. The Agents tab lives in one workspace; returning from another switches
workspace (intended, in help).

## 10. Tests

- `agent_peek`: clip/trim/box trim; byte caps cut at char boundaries; `rev` changes only with rows;
  cache TTL, eviction, boot change drops, mutex not held during a blocking mock read; due policy incl.
  the extra Idle/Done read; `call()` vs mock socket: slow → `Deadline`, garbage → `Decode`, oversized
  refused, daemon error → `Daemon{code}` → gone/unsupported, non-standard name → `NoSocket`.
- Route (`remote/tests/peek.rs`): GET 405; no secret off the tailnet 401/403; 13 entries or bad id
  400; same pane id on two hosts (no `host_id` → `ambiguous`, with `host_id` → that host's socket);
  remote host → `remote_host`; `known` → `unchanged`; deadline → `deferred`; total cap → `deferred`;
  default trait method → status-only.
- PC headless GPUI: command opens or brings back the tab; click navigates and records origin;
  shortcut returns with scroll and selection; keys after a menu/popup closes; stable order on status
  change; job stops when hidden or backgrounded; layout columns and visible range.
- Control: `grid` parse, help, output, window targeting.
- Android: peek parsing incl. `deferred`/`unavailable`; due policy; view preference; `GridReturn`
  (zen first, flag cleared on other tab change, never set in wide mode or on focus failure); poller
  off under overlays and in List view, stops on 404 and 401/403.

## 11. Manual QA (not done)

- [ ] PC: ~8 agents, 3 workspaces + 1 SSH host; updates while working; idle not polled (debug log);
  click and return by shortcut and tab from another workspace; narrow window; long names; Vietnamese;
  release mode. Native Windows page handling if a machine is available. Windows AltGr+G layouts
  (Czech/Slovak/Hungarian): Ctrl+Alt+G must not take AltGr+G typing.
  Fast scrollbar drag over many tiles may flash placeholder rows (only the visible rows are
  drawn).
- [ ] Phone: scroll, tap, Back to same scroll; background → no requests; older OFA; missing/wrong
  secret (no lockout after a minute); tablet split; zen; overlays.

## 12. Open questions (defaults)

1. SSH previews via `welcome.methods`: not possible (P0: `pane.read` not among herdr 0.9.5's welcome methods); local only.
2. Shortcut: Ctrl+Alt+G / Cmd+Alt+G.
3. Plain shells: no.
4. Phone default view: List.
5. One narrow `Backend::peek_targets` trait method (mirrors `tasks`): yes.

## 13. Phases

| id | files | done when | worker | reviewer |
|---|---|---|---|---|
| P0 | sandbox spike (ignored test) | §8 1-5 answered here | sonnet/medium | opus |
| T1 | `agent_peek/{api,read,clip,cache,due}.rs` + tests, `remote/pane_attach.rs`, `error.rs` (1 line) | typed errors, byte caps, boot-fenced cache, never past viewport | sonnet/high | opus |
| T2 | `remote/pump/ops.rs` (split), `remote/pump/peek.rs`, `remote/peek.rs`, `remote/api.rs`, `remote/tests/peek.rs` | host-aware resolve on UI thread, reads on HTTP thread, deadline/deferred, 405/401; `pump.rs` < 1,000; `just ci` | opus/high | opus |
| T3 | `agents_grid/*` + tests, `browser/location.rs` + Devices match sites, `window.rs`, `window/construct.rs`, `window/render.rs` | prepared-state render; job only visible+front; stable order; origin return | opus/high | opus |
| T4 | `controls.rs`, `controls/shortcuts/*.rs`, `controls/icon.rs`, `window/commands.rs`, `menus.rs`, `i18n/vi/window.tsv` | command, menu, shortcut, keys; headless tests | sonnet/medium | opus |
| T5 | `control/{protocol,server,client}`, `docs/cli.md` | `ofa grid [open]`, tests | sonnet/medium | sonnet |
| T6 | `Api.kt`, `AgentGrid.kt`, `AgentFilter.kt`, `TermLook.kt`, `AgentsTab.kt`, `Home.kt`, strings | grid, gated poller, 401/403/404 stops, Back rules, tests | sonnet/high | opus |
| T7 | QA, subjects | §11; `just format && just ci`; `just lint-linux`, `just lint-windows` | sonnet/low | opus |

Order: P0 → T1 → T2 ∥ T3 → T4 → T5; T6 after T2; T7 last.

## 14. Not verified

P0 answered fields, viewport behaviour and welcome methods (§8a). Note: `visible` follows the pane's scroll position, and `revision` does not change with output (use the clipped-row hash).
How each endpoint exposes its local client socket to the UI thread (follow `Op::Attachable`). Every
`Location::Devices` match site (re-grep in T3). Nothing built or run.
