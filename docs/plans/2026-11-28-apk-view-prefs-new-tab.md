# APK: remember terminal view options, New tab on the terminal screen

Status: done 2026-11-28 (plan reviewed; code reviewed by opus, 3 rounds; testDebugUnitTest + assembleRelease green; lintDebug red only on untouched Share.kt)
Path: full (adds keys to an on-disk preferences file)

## Goal and scope

Two changes to the Android app (`android/app/src/main/java/io/github/thangvofastboy/ofa/remote/`):

1. The terminal's view options in the header Actions menu (⚡) persist across app restarts. Today
   `Home.kt:161` holds `TermOptions` with `rememberSaveable` only, so a cold start resets them all.
   Persisted: `fit`, `paneOnly`, `zen`, `hideInput`, `wrap`, `navKeys`, `focus`.
   Not persisted (per user choice): `freeze` and `find`. They stay transient, so a reopened app never
   starts frozen or with the find bar open.
2. A "New tab" action on the terminal screen, which today has none. It goes in two places: the first item
   of the Actions menu (`TermActions.kt`), and a fixed button beside `ClaudeMenu`, to the right of the agent
   strip (`Terminal.kt:312-318`), outside the scrolling `LazyRow`, so many agents never push it off screen.
   Both call the existing `desk.run(Desk.Tab)` (`Home.kt:351`, `POST /api/command {"command":"tab"}`).
   No desktop or server change.

Out of scope: the Settings sheet toggles, which `Prefs` (`Settings.kt`) already stores; new-agent or split
actions on the terminal screen; any Rust/remote-server change; `AgentStrip`/`RenamableAgentStrip`, which
stay unchanged.

## Expected behaviour

- Turn Wrap on and Fit off, swipe the app away, open it: Wrap is on, Fit is off.
- Turn Freeze on, kill the app, reopen: Freeze is off.
- First install or an upgrade from 0.3.23: the `TermOptions()` defaults (fit, paneOnly, hideInput on).
- Only values that differ from the default are stored; a value set back to its default removes its key. A
  later release that changes a default then reaches every user who never changed that option.
- Rotation and process death still restore everything, `freeze` and `find` included, through the existing
  `rememberSaveable`; persistence only seeds the initial value.
- The chat bubble (`ChatBubble.kt:167`, also a `HomeScreen`) neither reads nor writes the stored options. It
  starts from `TermOptions()` as today, so Zen or Fit chosen in the small window never changes the full app.
- The options are per phone, shared by every paired computer.
- Actions menu → "New tab", or the fixed button: the computer opens a new tab in the focused workspace, and the
  strip shows it with the next snapshot. The button shows even when the computer has no agents.

## Design

- New file `TermLook.kt`, an `object TermLook` over SharedPreferences file `"look"`, which already holds the zoom
  (`TermScreen.kt:89`) and theme (`Theme.kt:111`); nothing listens to it. Not `"settings"`: `BubbleService`
  listens to that file (`WATCHED_PREFS`, `BubbleService.kt:488`).
  - Pure, testable:
    - `internal val LOOK_KEYS`: one table of `(key, getter, setter)` for the 7 persisted fields, keyed `view_fit`,
      `view_pane_only`, `view_zen`, `view_hide_input`, `view_wrap`, `view_nav_keys`, `view_focus`.
    - `internal fun lookOf(read: (key: String) -> Boolean?): TermOptions` starts from `TermOptions()` and applies
      each non-null read.
    - `internal fun TermOptions.lookChanges(): List<Pair<String, Boolean?>>`: each key with its value, or null
      when it equals the `TermOptions()` default (null means remove).
  - `fun load(context): TermOptions` and `fun save(context, options)` through `edit { }` (async `apply`).
- `Home.kt`:
  - New `HomeScreen` parameter `keepView: Boolean = true`. `ChatBubble.kt:167` passes `false`.
  - `rememberSaveable(...) { mutableStateOf(if (keepView) TermLook.load(context) else TermOptions()) }`.
  - `LaunchedEffect(view) { if (keepView) TermLook.save(context, view) }`. It saves the raw `view`, not `shown`,
    so the user's own `paneOnly`/`zen` under Focus are what get stored (`applyEdit`, `MenuBar.kt:24`). It covers
    every writer of `view` (`Home.kt:327` BackHandler, 432, 433, 467). The first run after load rewrites the same
    non-default keys, which does no harm.
  - The main-thread read is one small prefs file, like the zoom read already does.
- `TermActions.kt`: a new `newTab: () -> Unit` parameter; the first menu item is `R.string.new_tab_action`
  with `Icons.Rounded.Tab`, then a `HorizontalDivider` before All keys.
- `Terminal.kt`: a new `TerminalTab` parameter `newTab: () -> Unit`, placed before `expired` (Home.kt:441 passes
  `expired` as a trailing lambda). Between the strip's `Box(weight 1f)` and `ClaudeMenu` goes
  `GlassIconButton(Icons.Rounded.Add, stringResource(R.string.new_tab_action), newTab, size = 36.dp)` with a small
  end padding, matching `ClaudeMenu` (`ClaudeChip.kt:45-46`). `Home.kt` passes `{ desk.run(Desk.Tab) }` to both.
  The button shows only while the terminal itself shows (not on the secret form or an error banner, where ⚡ still
  offers New tab); in Zen it is the only way, since ⚡ is hidden.
- Strings: `new_tab_action` = "New tab" / "Tab mới" in `res/values/strings.xml` and `res/values-vi/strings.xml`.
  The existing `new_tab` reads only "Tab", which is too terse for a menu or a screen reader.

## Files

| File | Change |
|---|---|
| `TermLook.kt` (new) | key table, pure helpers, load/save |
| `app/src/test/.../TermLookTest.kt` (new) | see Testing |
| `Home.kt` | `keepView`, seed and save, wire `newTab` |
| `ChatBubble.kt` | pass `keepView = false` |
| `TermActions.kt` | New tab menu item |
| `Terminal.kt` | `newTab` parameter, fixed button |
| `res/values/strings.xml`, `res/values-vi/strings.xml` | `new_tab_action` |

## Risks

- Stored data: new keys only, in an existing file; nothing is migrated or removed. A downgrade ignores them.
- A stored `zen = true` or `focus = true` (Focus shows as Zen plus pane-only, `MenuBar.kt:18`) reopens the app
  with no header and no ⚡ menu. That is what persisting them means; Zen is left by Back (`Home.kt:327`) and the
  terminal's own exit (`leaveZen`, `Home.kt:432`). Accepted.
- File size: Home.kt is 747 lines and grows by about 8; Terminal.kt 548 lines, by about 5.

## Testing

- `TermLookTest` (JUnit, no Android):
  - Each of the 7 persisted fields flipped alone survives `lookChanges` → `lookOf`, and no other field changes.
  - `LOOK_KEYS` keys are distinct, and their set equals the 7 expected names.
  - `freeze`/`find` true are absent from `lookChanges` and false after `lookOf`.
  - `TermOptions()` gives only null (remove) entries; an empty read gives `TermOptions()`.
- Gate: `cd android && ./gradlew testDebugUnitTest lintDebug assembleRelease`. `just apk bump=false` is packaging
  only, not a gate (its default bumps `version.properties`).
- Manual on a phone; this is the only evidence for the Compose wiring:
  - Toggle Wrap, Zen and Fit, kill the app, reopen: they come back. Freeze resets.
  - ⚡ → New tab and the + button each create a tab, also on a computer with no agents.
  - The chat bubble opens with the defaults and does not change the full app's options.

## Open questions

- None blocking.

## Phases

One phase; it ends with the gate green and can merge on its own.

| Id | Files | Work | Done when | Difficulty | Critical | Worker | Reviewer |
|---|---|---|---|---|---|---|---|
| P1.T1 | `TermLook.kt` (new), `TermLookTest.kt` (new) | Test first (red), then key table, `lookOf`, `lookChanges`, load/save | `./gradlew testDebugUnitTest --tests '*TermLookTest*'` green | low | yes (on-disk prefs) | opus high | opus high + advisor |
| P1.T2 | `TermActions.kt`, `Terminal.kt`, both `strings.xml` | `new_tab_action`, menu item, `newTab` param + GlassIconButton | `./gradlew compileDebugKotlin` fails only at Home.kt call sites | low | no | sonnet medium | opus medium |
| P1.T3 | `Home.kt`, `ChatBubble.kt` | `keepView`, seed and save, wire `newTab` to both | full gate green | low | yes (persisted state wiring) | opus high | opus high |

T1 and T2 touch different files and can run in parallel; T3 depends on both.
