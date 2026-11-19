# Phone terminal: tap to click

Path: full
Status: plan reviewed 2026-11-12 (advisor rounds 1-2, fixes applied)

Note: the working tree already holds an uncommitted, unverified scroll fix in
`remote/api.rs`, `remote/stream.rs`, `remote/tests/stream_scroll.rs`,
`remote/tests.rs` and `Terminal.kt`; task diffs from `Base` include it.

## Goal and scope

On the Android app's Terminal tab, a tap on the screen clicks that spot in the
terminal on the computer, so buttons, menus and links of a mouse-aware TUI
(Claude Code, lazygit, htop, nvim with `mouse=a`) work from the phone.

Not in scope: drag, right-click, long-press (long-press stays text selection),
hover, clicks into panes whose program does not read the mouse (they do nothing,
as on the desktop, which only forwards clicks when the pane reports the mouse).

Example: lazygit fills the focused pane; the phone shows the whole tab. The user
taps the "Commits" panel title on row 12, 3rd character. The phone sends
`POST /api/terminal/click {"row":12,"offset":2,"text":"<row 12 as shown>"}`. The computer finds the pane
under row 12, the cell holding UTF-16 offset 2 of that row's rendered text,
and sends Herdr `Mouse Down(Left)` then `Mouse Up(Left)` at that cell, pane-local
(or `Pixels` when the pane asked for SGR pixel mouse), exactly as a desktop
click. Answer: `{"queued":true}`. The same tap over a plain shell answers
`{"queued":false}` and nothing is sent.

## Design

Coordinates: the phone cannot map pixels to columns reliably (its font gives
non-ASCII symbols other widths; wrapping; the server's realign `ESC[nG` is
ignored by the phone parser). So the phone sends the **row index of the frame
it received**, the **UTF-16 offset of the character under the finger** and the
**row's text as shown**. `getOffsetForPosition` returns a caret boundary (a tap
on a glyph's right half gives the next offset), so the phone steps back one
when the tap x is left of `getBoundingBox(offset).left` (and clamps to the last
character). Clamp the offset to `length - 1` before `getBoundingBox` (it may
reject `offset == length`); an empty row is `Outside`. Verified facts: phone row text is exactly the concatenation of
`push_symbol` outputs for non-skip cells (`parseAnsi` drops the server's
`ESC[nG` realign; `highlight` only adds styles), except the phone's `render`
may pad spaces after the end to draw the cursor. The server maps offset to column by
re-walking the same row: non-skip cells, each contributing the UTF-16 length of
what `push_symbol` writes for it. Exact by construction, and testable as a pure
function next to `render`.

Server (`crates/ofa`):
- `remote/terminal.rs`: `pub(crate) fn column_at(frame: &FrameData, row: u16, offset: u32, shown: &str) -> Spot`
  where `enum Spot { Column(u16), Changed, Outside }` (enum on both sides; a
  string only at the wire)
  using the same cell walk and symbol encoding as `render` (share one helper so
  they cannot drift). Stale guard: it rebuilds the row's text and returns
  `Changed` unless it equals `shown` after trimming trailing spaces on both. A
  whole-revision check would refuse constantly while a spinner animates; a
  per-row check fails closed only when the tapped row itself changed.
- `remote/screen.rs`: `pub(crate) fn click(cx, row, offset, pane_only)`:
  frontmost view, same frame the phone saw (`crop` to focused pane when
  `pane_only`), `column_at`, then convert to tab coordinates (add the pane's
  `inner_rect.x/y` when `pane_only`) and call `crate::terminal::wheel_target`
  with `cell_width = cell_height = 1.0` at `column + 0.5, row + 0.5`. Refuse
  (`queued:false`) unless `hit.mouse_reporting`. Send `Down(Left)` then
  `Up(Left)` with `hit.mouse_event` via `ConnectionBridge::send_input` to
  `hit.target`. If Down queues but Up fails, return the failure, never
  `queued:true`. Popups: `screen()` renders `frame.frame` without the popup,
  so while `surface.popup` is `Some` answer `queued:false, reason:"popup"`
  rather than click something the phone cannot see.
- Answers: `{"queued":true}`, or `{"queued":false,"reason":"no_mouse"|"changed"|"popup"|"outside"}`.
- `remote/pump.rs`: `Op::Click { row, offset, pane_only }`, `Backend::click`.
- `remote/api.rs`: route `POST /api/terminal/click`, in the POST-only list,
  `terminal_gate` first (allow_terminal, secret on LAN, lockout) — this is the
  whole gate `/api/terminal/input` uses (`type_in`, verified), body `{"row","offset","text"}`
  validated: integers, `0 <= row < 500` (phone MAX_ROWS), `0 <= offset <= 4096`,
  `text` a string of at most 4 KiB (the request body cap `http::MAX_BODY` is
  8 KiB; a row is at most a few hundred cells);
  400 `bad_request` otherwise. Pane-only from the existing `x-ofa-pane` header.
  api.rs is 880 lines: put the handler in a new `remote/click.rs` if it would
  pass ~950.
- Every `Backend` impl in tests gets the method (no default impl, so a missing
  backend fails to compile).

Phone (`android/`):
- `Api.kt`: `suspend fun click(row: Int, offset: Int, paneOnly: Boolean, secret: String?)`
  posting the body, `x-ofa-pane: focused` when `paneOnly` (same as `screen`).
- `Terminal.kt` `TermCanvas`: each row `Text` keeps its `TextLayoutResult`
  (`onTextLayout`) and gets a small
  **non-consuming** detector in the pinch code's `awaitEachGesture` style: one
  pointer, moved less than touch slop, released before the long-press
  timeout, nothing consumed by others. It then reports
  `(originalRow, charOffset, rowText)`. `originalRow` is the index in
  `frame.rows` before `hideInput` filtering: a pure helper returns the kept
  indices, unit-tested beside `ViewLogicTest`. Long-press selection and swipe
  scrolling must still work: device check.
- `TerminalTab`: tap → `call { api.click(row, offset, view.paneOnly, secret.value) }`,
  light haptic when `Prefs.haptics`. Not sent while `view.freeze` (frame may be
  stale) — or allowed? Default: not sent.
- An older computer answers 404: say `needsUpdate` once, as other calls do (already in `call`).

Docs: `docs/remote.md` endpoint table gets `/api/terminal/click`.
CLI: no `ofa` command (the phone is the only caller; nothing for agents).

## Risks

- Security: a click is input into a shell-capable pane. Same gate as
  `/api/terminal/input` (allow_terminal, secret on LAN, lockout). Bounded body.
- Compatibility: new endpoint only; old phones never call it; new phone on old
  computer gets 404 → "needs update".
- Stale frame: the phone is a feed tick plus network behind. The per-row text
  guard refuses a tap whose row changed; a change elsewhere on screen does not
  block it.
- Gesture conflicts with selection/scroll: device check required.
- Performance: one request per tap, under the `inputs` mutex like typing.

## Testing

- Rust unit: `column_at` stale guard (changed row → None, cursor padding
  ignored), popup refused, Up failure surfaced (if mockable), with ASCII, wide CJK (skip cells), emoji (surrogate
  pair), control chars rendered as space, offset past end → None, row out of
  range → None. Location: `remote/tests/click.rs` (new file).
- Rust API: bad bodies → 400; terminal off → 403; secret missing → 403;
  good body reaches the mock backend with the parsed row/offset/pane_only.
  Same new test file.
- Gates: `just format`, `just ci` (only when the user asks, per memory).
- Kotlin: none for gestures; build with the existing Android build.
- Manual on device: lazygit/Claude Code menu tap; long-press select still works;
  swipe still scrolls; tap in plain shell does nothing; whole-tab and pane-only;
  wrap (zoomed in) mode.

## Open questions (defaults chosen)

1. Tap while frozen: default not sent.
2. Feedback when nothing was clicked: say why once per screen through `onSay`
   ("this program does not use the mouse", "the screen changed, tap again",
   "close the popup on the computer first"); silence would look broken.
3. Double tap (word select in TUIs): out of scope; two taps send two clicks.

## Phases

### P0 — scroll fix follow-up (already in the working tree, unverified)

Herdr turns one wheel event into one wheel button for a mouse-reporting
program, whatever its count (`crates/ofa/src/terminal.rs:271-273`). So for
Claude Code and other mouse TUIs a phone swipe is one notch per request.

| id | files | work | done when | difficulty / severity | worker | reviewer |
|---|---|---|---|---|---|---|
| P0.T1 | `remote/screen.rs`, `remote/tests/stream_scroll.rs` | `screen::scroll`: when the focused pane has `mouse_reporting`, send `min(abs(lines), 16)` one-line wheel events (sent as one `ClientShellPaneInput` message, one queue slot; that Herdr turns each event into its own wheel button is unverified, no Herdr source here — device check); otherwise one counted event as now. Pure helper for the event list, tested | `cargo test -p ofa --locked remote::` green | pattern / normal | opus medium | opus high | Base 9000ff1e — reviewed round 1, minors fixed |

### P1 — computer: `/api/terminal/click` (mergeable alone; old phones unaffected)

| id | files | work | done when | difficulty / severity | worker | reviewer |
|---|---|---|---|---|---|---|
| P1.T1 | `remote/terminal.rs`, `remote/tests/click.rs`, `remote/tests.rs` | `column_at` + shared row-text helper used by `render`; unit tests (ASCII, CJK skip cells, emoji, control→space, empty symbol, stale row, cursor padding, out of range) | `cargo test -p ofa --locked remote::` green (render shares the helper) | new logic / normal | opus medium | opus high |
| P1.T2 | `remote/screen.rs`, `remote/pump.rs`, `remote/api.rs` (or new `remote/click.rs`), test backends in `remote/tests/*.rs`, `docs/remote.md` | tests first (red), then `screen::click`, `Op::Click`, `Backend::click`, route + validation + gate, answers; API tests in `remote/tests/click.rs`, one per gate check `type_in` has | `cargo test -p ofa --locked remote::` green; `just check-file-size` | serious (shell input over network) | opus high | opus high + advisor |

P0.T1 and P1.T2 both touch `screen.rs`: P0 first. T2 depends on T1 (same test file): sequential.

### P2 — phone: tap to click

| id | files | work | done when | difficulty / severity | worker | reviewer |
|---|---|---|---|---|---|---|
| P2.T1 | `Api.kt`, `Terminal.kt`, `values/strings.xml`, `values-vi/strings.xml`, `ViewLogicTest.kt` | `Api.click`; kept-row helper + test; non-consuming tap detector per row; caret→char offset; call + haptic + `onSay` reasons; not sent while frozen | Android unit tests and assemble green (`cd android && ./gradlew test assembleRelease -q` (the `just apk` recipe's build, without its version bump)) | new gesture logic / normal | opus medium | opus high |

Gates at the end (only when the user asks): `just format`, `just ci`, Android build. Device QA list in Testing.

## Review log

- P0.T1: round 1 clean (minors fixed: `pub(super)`, `lines != 0` doc). Unverified: Herdr turning each batched wheel event into its own button.
- P1.T1: round 1 clean; `column_at` is dead code until P1.T2 uses it, so T1 lands with T2.
- P2.T1: round 1 found a compile error from the scroll fix (`submit` returned `send`'s Job) — fixed; taps past the end of a wrapped line now ignored (reviewer's fix). Accepted with reasons: a tap that clears a selection also clicks (selection is meant for the frozen screen, where taps are blocked); fling past the edge now sends wheel notches to mouse TUIs (that momentum is the scroll fix the user asked for) — both device checks.
- P1.T2: round 1 — added required `revision` (stale focus guard), lockout test, `surface_ready` refusal. Round 2 — revision now checked in whole-tab mode too (pane-only toggled before the next frame). Accepted: unreachable popup arm in `click`; gate fixtures exposed from `tests/terminal.rs` (same pattern as `code_view/tests`), moving them to `tests.rs` is a follow-up.
- Nothing compiled or tested (user chose no test runs). Owed: `just format`, `just ci`, `just lint-linux`, Android `./gradlew test assembleRelease`, device QA.
