# Header: Claude profile, usage and context as coloured meters (desktop + APK)

Status: plan reviewed 2026-12-07 (advisor 2 rounds; round-2 blocker fixed with its option a)

Path: full
Branch: feat/header-usage-meters (worktree ../OFA-header, from main b46cb7d9)

## Goal and scope

The user wants to see, at a glance and without opening a panel, on both apps:

- the active Claude profile (claude-swap account) name;
- 5-hour and 7-day usage as coloured % meters;
- the context fill of the Claude session used last (what `claude_status`
  already reads, not per focused pane) as a coloured % meter.

Colour by level through the existing `usage::model::Severity` (`Normal` < 60,
`Warning` 60..80, `Critical` >= 80) and `usage/render.rs::color`. The user
earlier suggested 85 for red; one threshold set for every meter beats two, so
the existing 80 stays (open question 1).

Not in scope: CPU/RAM/disk bars, per-pane command progress (separate items),
new settings, any change to how usage or context is read.

### What exists (do not rebuild)

- Desktop status bar already draws usage windows with meters and severity
  colours: `crates/ofa/src/usage/render.rs` (`render_usage`, `usage_segment`,
  `meter` :316, `color` :292). It also draws the Claude label and a separate
  context figure: `crates/ofa/src/window/status_bar.rs:436` uses
  `claude_status::Status::context_label()` ("ctx 45k").
- `claude_status::Status` (`crates/ofa/src/claude_status.rs`) holds `model` and
  `context` tokens, read off the UI thread every 5 s.
- `claude_session::window_size::window_size(model, used) -> Option<Window>`
  gives the context window for a model.
- Phone overview (`crates/ofa/src/remote/pump.rs`, `screen.rs`) already sends
  `usage.providers[].windows[] {title, used, resets_at}`,
  `profiles {current, list[{name, five_hour, seven_day}]}`, and `claude` as one
  label string ("Opus · high · ctx 45k").
- Android header `CompactHeader` (`android/.../remote/Chrome.kt:94`) shows
  `usageHeadline(overview)` as text ("work · 5h 34% · 7d 12%", Chrome.kt:230),
  dropped below 400 dp. `UsageCard` has a private `Meter(fraction)`
  (Overview.kt:319, thresholds 70/90).

### Behaviour

Desktop status bar, Claude segment. Windows come from
`claude_session/window_size.rs:14-39`: current models have 1M, Haiku 4.5 has
200k, Opus 4.5 / Sonnet 4.5 give `None`.
- Opus (1M), 90k context: `Opus · high · [=---------] 9%`, green.
- Haiku 4.5 (200k), 170k context: `[========--] 85%`, red.
- Model with no known window: today's "ctx 90k" text, no meter.
The window is `window_size(model, context)`. `Status` is rebuilt every read,
so there is no previous window to pass to `largest`; the only jump is a Haiku
4.5 session that passed 200k before compacting, which is accepted.

Desktop usage segment with claude-swap profile `work` active: the profile name
precedes the existing windows: `work  5h [==--] 34%  7d [=---] 12%`. No
claude-swap: unchanged.

Phone header, overview with profile `work` 34%/12% and context 45%:
`work  [5h ▮▮▯▯]  [7d ▮▯▯▯]  [ctx ▮▮▯▯]`, three small meters coloured by the
same thresholds; tap opens the usage card as today. Below 400 dp: meters only,
no labels. Missing data: that meter is not drawn.

## Changes

1. `claude_status.rs`: `Status::context_percent() -> Option<f32>` using
   `window_size(model, context)` directly; `None`
   without model, context or a known window. Add `profile: Option<String>`
   to `Status`, filled in `claude_status::read` from `claude_swap::current(home)`
   (`claude_swap/switch.rs:42`, one small file read) inside the existing 5 s
   background loop (`window/construct.rs:76`, repaints only on change). Tests in
   a new topic file `claude_status/tests/context_percent.rs` (turn `tests.rs`
   into the parent that declares it).
2. Desktop status bar: draw the context as `meter` + percent where
   `context_percent()` is `Some`, else today's label. In `usage/render.rs` make
   `meter` (:316, private) and `color` (:292, `pub(super)`) `pub(crate)`, and
   change `meter` to take `used: f32`. The `part` closure in
   `window/status_bar.rs:442` takes `label: String`; let it take an element.
3. Desktop Claude segment: show `Status::profile` first when it is `Some` (done in the Claude segment, not the usage one: same struct, less code). Do not
   use `menu.swap_current` (`menu/state.rs:85`): it is filled only when the
   usage panel opens.
4. Remote overview: add `context_percent` (number or null) next to `claude` in
   `screen.rs`/`pump.rs`. Additive field; old phones ignore it. No remote test: it is a one-line
   mirror of the untested `screen::claude`; the logic is tested in P1.T1. Document it in the overview fields of
   `docs/remote.md:228`.
5. Android:
   - Parse `context_percent` in `Models.kt:95` (optional, default null).
   - Turn the choice logic of `usageHeadline` (`Chrome.kt:230-242`: current
     profile first, then provider windows) into a data function returning the
     profile name and `(tag, percent)` pairs; `usageHeadline` and the header
     both use it. Update `ViewLogicTest.kt:30-34`.
   - Move `Meter` out of `Overview.kt:319` as an `internal` composable with one
     `levelColor(percent)` at 60/80; fix its comment there. Used by `UsageCard`
     and the header.
   - `CompactHeader` (`Chrome.kt:98`, caller `Home.kt:484`) gets a
     `HeaderMeters` row (profile name, 5h, 7d, ctx) in place of the text.
   - Unit tests for `levelColor` thresholds, the data function and parsing.

## Risks

- Desktop status bar width: the meter replaces text of similar width; check a
  narrow window that nothing clips.
- Phone header width: three meters must fit at 360 dp; labels hidden < 400 dp.
- Changing `Meter` thresholds 70/90 -> 60/80 changes the usage card colours
  (intended: one scale everywhere).
- Context window: with 1M windows the meter mostly reads low; that is the
  truth, not a bug. Models without a known window keep the token text.
- Protocol: only an additive JSON field.

## Verification

- `cargo test -p ofa claude_status`, the new remote test, `just ci` (user runs).
- `./gradlew testDebugUnitTest` (user runs).
- Native: desktop status bar wide and narrow, light and dark; phone header at
  360 dp and 420 dp.

## Open questions (defaults)

1. Red threshold 80 (existing) or 85 (user's earlier pick)? Default 80, one
   scale everywhere.
2. Desktop placement: status bar (where usage and context already live) rather
   than the titlebar, which holds tabs and the daemon status. Default: status
   bar. Ask the user at step 4.

## Phases

One phase; all three tasks touch different files and run in parallel. The
shared contract: `claude_status::Status::context_percent(&self) -> Option<f32>`
(0..=100) and `Status::profile` (`Option<String>`), overview field
`context_percent` (number or null).

| Task | Files | Work | Done when | Difficulty / critical | Worker | Reviewer |
|---|---|---|---|---|---|---|
| P1.T1 | `claude_status.rs`, `claude_status/tests.rs`, `claude_status/tests/context_percent.rs`, `usage/render.rs`, `window/status_bar.rs` | Changes 1-3 | `cargo test -p ofa claude_status` green (user runs) | new logic, several files / normal | opus medium | opus high |
| P1.T2 | `remote/screen.rs`, `remote/pump.rs`, `remote/tests/` new topic file, `docs/remote.md` | Change 4 | `cargo test -p ofa remote` green (user runs) | small / critical (network API) | opus high | opus high + advisor |
| P2.T1 | `android/.../remote/Models.kt`, `Chrome.kt`, `Overview.kt`, `Home.kt`, new `Meter.kt`, `ViewLogicTest.kt` + new test | Change 5 | `./gradlew testDebugUnitTest` green (user runs) | pattern-based UI / normal | sonnet medium | opus medium |

## Execution (2026-12-07)

Main session did P1.T1, P1.T2, P2.T1 (user's choice). One opus-high review of
the whole diff: blocking Kotlin `Level` redeclaration fixed (reuse Health.kt
`Level`, new `usageLevel`); `color`/`calm` back to `pub(super)`; JSON percent
rounded. Skipped: a `context_percent` parsing test (JVM tests have no org.json
on main). Not built or tested: `just ci`, `./gradlew testDebugUnitTest`, native
QA pending. Uncommitted.
