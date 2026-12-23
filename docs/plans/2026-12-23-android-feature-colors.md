# Android: colour by feature, AMOLED by default, Dark/Light mode

Status: plan reviewed 2026-12-23
Path: full
Branch: `feat/android-feature-colors` (worktree `OFA-f10-colors`)
Code root: `android/app/src/main/java/io/github/thangvofastboy/ofa/remote` (below: `remote/`)

## Goal and scope

User request: more colour on icons, cards and actions, a modern and more colourful look, and an AMOLED
look with black as the main colour that is easy on the eyes.

User decisions:

1. Colour follows the feature. Each feature has one fixed hue. An icon sits on a rounded badge tinted
   with that hue, a card gets a slim stripe or border in its hue, and an action is tinted by what it does.
   The look stays clean and calm.
2. AMOLED becomes the default theme for anyone who never picked a theme. A saved choice is kept.
   AMOLED is upgraded: a pure `#000` canvas, slightly lifted cards with hairline borders, accents tuned
   for black, and AA contrast.

3. (Added 2026-12-23.) A mode setting with Follow system, Dark and Light, defaulting to Dark. A dark
   pick and a light pick are each remembered. Following the system switches live, including the bar
   icons.

In scope: the phone and tablet Compose UI, `Theme.kt`, shared components, and the screens listed under
Treatment.

Out of scope:

- Layout or size changes beyond the badge footprint rule below.
- Terminal cell colours. They are the daemon's and stay untouched.
- Home-screen widgets (`widget/`). They don't read `Palette`.
- The desktop app.
- A "colourful on/off" toggle. None is added (the mode setting in decision 3 is the only new setting); the existing `UiPrefs.hudAccents` keeps hiding card stripes.

## Hue table (one definition)

New file `remote/FeatureHue.kt` holds `enum class FeatureHue(val dark: Long, val light: Long)`.

- Entries are sorted by name between `// keep-sorted start/end`. `scripts/check-sorted.py` scans only
  `*.rs/*.toml/*.py/*.sh`, so for Kotlin the markers are a convention, not enforced. The script is not
  extended.
- `dark` is used on themes with `isLight == false`, and `light` on light themes.
- The values are Tailwind 400 shades for dark and 700 shades for light. They were checked by script
  against all 11 themes; see Contrast.

| Entry | Feature(s) | Hue | dark | light |
|---|---|---|---|---|
| Agents | Agents tab (computer + hub), new agent, agent rows, notification settings (they are about agents) | green | `#4ADE80` | `#15803D` |
| Chat | Chat tab, chat and voice settings, chat links | violet | `#A78BFA` | `#6D28D9` |
| Cleanup | Cleanup screen and quick action | orange | `#FB923C` | `#C2410C` |
| DevLoop | Activity, reports, dev tools, changes / diffs, PR stack | pink | `#F472B6` | `#BE185D` |
| General | Studio tab, general and security settings, theme, refresh, quick switch, PC notifications chip | slate | `#94A3B8` | `#475569` |
| Monitor | Hub System tab, health and machine meters, background settings | teal | `#2DD4BF` | `#0F766E` |
| PcControl | PC control screen, clipboard push and pull | fuchsia | `#E879F9` | `#A21CAF` |
| Tailnet | Tailscale / network settings, browser (port forwarding) | blue | `#60A5FA` | `#1D4ED8` |
| Tasks | Hub Tasks tab, dispatch (rocket), agent task tree | indigo | `#818CF8` | `#4338CA` |
| Terminal | Terminal and Workspaces tabs, terminal settings, split and new-tab actions | cyan | `#22D3EE` | `#0E7490` |

Status separation was checked by script: the hue angle of each entry was compared with each theme's
`good` / `warn` / `bad`.

- The amber, yellow and lime candidates were dropped. They sat on `warn` or `good` on several themes,
  and Tasks amber equalled the AMOLED, matrix and amber `warn` (`#FBBF24`).
- A rose candidate was dropped, because it sits on `bad`.
- Sky and a separate Workspaces entry were merged away, to stay at 10 hues.
- Two overlaps remain, and both are the user's explicit picks: Agents green is about 0–16° from `good`,
  and Cleanup orange is about 4–16° from `warn`. The rule below keeps them apart in use. Identity colour
  sits on badges, edges and the selected tab; status colour sits on dots, pills, meter fills and status
  text.
- The closest hue pairs are Monitor/Terminal (15°) and Chat/Tasks/Tailnet (21°). They rarely appear on
  the same screen, and in practice the 400 shades stay apart.

Not in the table, on purpose:

- **Overview / home uses the theme accent** (`Palette.accent`). It is the app's own identity, and it
  follows the custom accent when one is set.
- **Destructive actions use `Palette.bad`**, with `theme.on(bad)` for content on a red fill. This is the
  pattern `CleanupScreen.kt:290` already uses, so there is no second red.
- **Status keeps `good` / `warn` / `bad`.** A status colour always wins over a feature hue: metric
  levels, `StatusPill`, `tone`/`statusTone` card edges, and connection dots. Agents green next to
  `good` green is acceptable, because status appears only in status contexts.

Mappings sit beside the enum in `FeatureHue.kt` as exhaustive `when` extensions, so nothing is listed twice
and `ComputerTabs.kt` stays untouched (other branches edit it):

- `val ComputerTab.hue: FeatureHue?`: Overview→null (accent), Workspaces→Terminal, Agents, Terminal, Chat.
- `val HubTab.hue: FeatureHue`: System→Monitor, Tasks→Tasks, Agents→Agents, Studio→General.
- `val AppFeature.hue: FeatureHue`: Browser→Tailnet, Changes→DevLoop, Cleanup, Reports→DevLoop,
  DevTools→DevLoop, PcControl.
- `SettingsSection` is `private` in `SettingsSheet.kt`, so its mapping is a `when` there:
  - Notifications→Agents, General→General, Chat→Chat, Terminal→Terminal, Voice→Chat
  - Background→Monitor, Network→Tailnet, Security→General
  - All→none (the filter chip only)

The alternative of a colour-named palette enum plus mappings was considered. It was rejected because the
lead asked for one table of feature hues, and several features (Tailnet, Monitor, Tasks) belong to
no existing enum. Call sites for them would otherwise pick raw colours and drift.

`UiPrefs.customAccent` changes only the theme accent (Overview, selection and focus). It never changes a
feature hue.

## Pure derivation (no Compose runtime, no Context)

These go in `FeatureHue.kt`. All are plain functions of `(FeatureHue, DarkTheme)`, so a JVM unit test can
cover them. Test deps are junit + json only, and existing tests already use Compose `Color`.

- `fun contrastRatio(a: Color, b: Color): Float` gives the WCAG ratio from `Color.luminance()`. Both
  colours must be opaque, so composite first.
- `private fun fill(color: Color, theme: DarkTheme, surface: Color): Color` is the raw helper:
  `color.copy(alpha = if (theme.isLight) 0.12f else 0.16f).compositeOver(surface)`. It never calls `on`,
  so there is no recursion.
- `fun FeatureHue.on(theme: DarkTheme): Color` picks `dark` or `light` by `theme.isLight`. It then runs a
  bounded guard: for `t` in 0, 0.05 … 1.0 (21 steps at most), `c = lerp(base, theme.text, t)`, and it
  returns the first `c` with `contrastRatio(c, fill(c, theme, s)) >= 3` for every
  `s in {canvas, card, raised}`. If none passes, it returns the `t = 1` value. Nord `raised` is the binding
  case (Chat 2.95, Tasks 2.74 before the guard). The guard also protects any theme added later.
- `fun FeatureHue.badgeFill(theme: DarkTheme, surface: Color): Color` is `fill(on(theme), theme, surface)`.
- `fun FeatureHue.edge(theme: DarkTheme): Color` is `on(theme).copy(alpha = 0.30f)` and is used for
  hairline borders.
- Compose-facing getter: `val FeatureHue.color: Color get() = on(Palette.theme)`. It reads snapshot
  state, so a theme switch repaints at once.

## AMOLED upgrade (`Theme.kt`)

| Field | Old | New | Why |
|---|---|---|---|
| canvas | `#000000` | `#000000` | pure black |
| card | `#0A0A0A` | `#0E0E10` | visible lift off black |
| raised | `#161616` | `#18181B` | second lift (zinc-900) |
| line | `#262626` | `#3F3F46` | `outlineVariant` = line at 50%. The old hairline almost vanished; the new one composites to about `#26262B` on card. `glass()` shadows don't show on `#000`, so separation comes from border and lift |
| text | `#EDEDED` | `#F4F4F5` | 19.1:1 on canvas |
| muted | `#8A8A8A` | `#A1A1AA` | 7.5:1 on card, 6.9:1 on raised |
| accent | `#60A5FA` | `#60A5FA` | 8.3:1 on black, kept |
| accentSoft | `#16263D` | `#0F1E33` | darker, less murky on black |
| good / bad / warn | defaults | `#34D399` / `#F87171` / `#FBBF24` | brighter 400 shades for black |

Name stays "AMOLED", key stays `amoled`.

The brighter `bad` would put the hard-coded `onError = Color.White` (`Theme.kt:196`, `:225`) at 2.77:1,
and `onTertiary = Color.White` on `good` is already about 2:1. In the same edit, both become
`theme.on(theme.bad)` and `theme.on(theme.good)`, in both colour schemes. `on()` reaches at least 4.09:1
on `bad` on every theme; Nord is the lowest.

## Dark / Light mode and the default theme (scope addition, 2026-12-23)

The user asked for a mode setting: **Follow system / Dark / Light**, default **Dark**.

- Dark uses the chosen dark theme (default AMOLED).
- Light uses the chosen light theme (default Tactical Light).
- Follow system switches between the two live.

### Model (`Theme.kt`, pure and testable)

- `enum class ThemeMode(val key: String) { System("system"), Dark("dark"), Light("light") }`. Its order is
  the segmented row's order, so it gets no keep-sorted markers.
- `data class Look(val mode: ThemeMode, val dark: DarkTheme, val light: DarkTheme)`, with
  `fun Look.theme(systemDark: Boolean): DarkTheme = when (mode) { Dark -> dark; Light -> light; System -> if (systemDark) dark else light }`.
- `const val DEFAULT_DARK = "amoled"`, `const val DEFAULT_LIGHT = "tactical-light"`.
- `fun lookFrom(mode: String?, legacy: String?, dark: String?, light: String?): Look` is the migration,
  with no Context:
  - mode = the saved `mode` if it is known. Otherwise, if the legacy `theme` key names a known theme, mode
    = Light when that theme `isLight`, else Dark. Otherwise Dark.
  - dark slot = the saved `dark` key if it names a theme with `!isLight`. Otherwise the legacy theme if it
    is dark. Otherwise AMOLED.
  - light slot = the saved `light` key if it names a theme with `isLight`. Otherwise the legacy theme if it
    is light. Otherwise Tactical Light.
  - A key in the wrong slot (for example a light key saved as `dark`) falls back to that slot's default.
- These replace the three `THEMES.first()` sites: the `Palette.baseTheme` initial value, the `load`
  fallback and `UiPrefs.kt:172` `resetDefaults`.
- `resetDefaults` calls a new `Palette.reset(context)`, which writes explicit `mode=dark`, `dark=amoled`
  and `light=tactical-light`.
  - It doesn't remove keys: with them gone, the legacy `theme` key would bring the old theme back through
    `lookFrom`.
  - It doesn't go through `choose`, which writes one slot and can flip the mode.
- `fun Look.pick(theme: DarkTheme): Look` is pure; see Picking. `Palette.choose` only stores its result.

| Saved in `look` prefs | mode | dark | light | Shown (system dark / light) |
|---|---|---|---|---|
| nothing (never picked) | Dark | AMOLED | Tactical Light | AMOLED / AMOLED |
| `theme=cyber` (legacy) | Dark | Cyber Cyan | Tactical Light | Cyber / Cyber |
| `theme=tactical-light` (legacy) | Light | AMOLED | Tactical Light | Light / Light |
| `theme=gone` (legacy, unknown) | Dark | AMOLED | Tactical Light | AMOLED / AMOLED |
| `mode=system, dark=nord, light=tactical-light` | System | Nord | Tactical Light | Nord / Light |
| `mode=bogus, dark=tactical-light` | Dark (legacy absent) | AMOLED (wrong slot) | Tactical Light | AMOLED |
| `theme=cyber`, then reset (`mode=dark, dark=amoled, light=tactical-light`) | Dark | AMOLED | Tactical Light | AMOLED / AMOLED |

### Persistence

The existing `look` SharedPreferences file is reused, with new keys `mode`, `dark` and `light`.

- The legacy `theme` key is read only for migration. It is never rewritten or deleted, so a downgrade
  still finds it.
- Nothing is written on load. The new keys are written when the user changes the mode or picks a theme.
- **An existing user who never picked a theme switches from Cyber Cyan to AMOLED on update.** That is the
  intended result of decision 2.
- The custom accent still overrides the accent of whichever theme is shown.

### Picking

- `Palette.setMode(context, mode)` stores the mode.
- `Look.pick(theme)` is the pure rule:
  - It puts the theme in the slot matching `theme.isLight`.
  - If the mode is a fixed mode of the other lightness, it switches the mode to match, so the user sees
    what they picked.
  - In System mode it leaves the mode alone, and the picker labels which slot is in use now.
- `Palette.choose(context, theme)` stores `look.pick(theme)`: the mode and both slots.

### Following the system, live

- `Palette` keeps `var systemDark by mutableStateOf(true)`, set from the configuration's
  `uiMode and UI_MODE_NIGHT_MASK == UI_MODE_NIGHT_YES`:
  - in `onCreate` before `setContent`;
  - in `onConfigurationChanged` of `MainActivity`, `Share` and `ChatBubble`. All three declare
    `configChanges=...|uiMode` (`AndroidManifest.xml:38/53/68`), so they don't restart.
- The helper is the pure `fun isNight(uiMode: Int): Boolean`, plus `Palette.followSystem(configuration)`.
  Only `UI_MODE_NIGHT_NO` counts as light; `YES` and an undefined value count as night. This matches the
  Dark default and `systemDark`'s initial `true`.
- It isn't read through `isSystemInDarkTheme()` in composition, because screens read the `Palette`
  globals, and writing state during composition would recompose backwards.

### System bars

All three activities hard-code `SystemBarStyle.dark(TRANSPARENT)` (`MainActivity.kt:108`, `Share.kt:274`,
`ChatBubble.kt:152`). The status and navigation bar icons are therefore white on Tactical Light today,
which is an existing bug.

- `OfaTheme` adds `LaunchedEffect(theme.isLight)`. It sets
  `WindowCompat.getInsetsController(window, view).isAppearanceLightStatusBars` and
  `isAppearanceLightNavigationBars` to `theme.isLight`, with the window from `LocalActivity.current`.
- This one place covers all three activities. The `enableEdgeToEdge` calls stay as they are.
- `OfaTheme { }` has exactly three hosts: `MainActivity.kt:126`, `Share.kt:281` and `ChatBubble.kt:158`.
  All are Activities and none is nested, so each one owns its own bars.
- If `LocalActivity.current` is null (no Activity host, such as a preview), the effect does nothing.
  `BubbleService`'s overlay doesn't use `OfaTheme`.

### UI

- **Settings → General:** an "Appearance" row with a `SingleChoiceSegmentedButtonRow` (Follow system /
  Dark / Light). This is the same Material component `SettingsSheet.kt` already uses. The `Toggle`-style
  leading badge uses the General hue.
- **UI Studio** (`UiStudio.kt:94-117`) and the header `ThemeDialog` (`Chrome.kt:479`): the single list
  becomes two groups, "Dark themes" and "Light themes", each with its own check mark for its slot. Swatches
  are unchanged.
- **Strings** (added in P1.T1 as one contiguous block per locale, to keep conflicts with other branches
  in one hunk): add them to `values/strings.xml` and `values-vi/strings.xml`: `appearance`,
  `appearance_hint`, `theme_mode_system`, `theme_mode_dark`, `theme_mode_light`, `themes_dark`,
  `themes_light`, `theme_in_use_now`.
- **The light theme:** keep the existing Tactical Light (`#F1F5F9` canvas, white cards). The script
  already passes all 10 feature hues on it: icons on a badge are at least 3.46:1, and content on a filled
  hue is at least 4.5:1. `FeatureHueTest` covers it like every other theme. No second light theme is
  added; see the open questions.

AMOLED moves to the top of `THEMES`, so the dark group lists the default first.

## Treatment per component

Badge footprint rule: a badge replaces an icon only where the old icon plus its padding already had room,
so row height and width don't grow. The 15–16 dp leading icons in chips and pills are too small for a
badge and get tint only.

| Component (file) | Change | Default when no hue |
|---|---|---|
| `FeatureIcon(icon, hue, size = 28.dp, contentDescription)` (new, `FeatureHue.kt`) | rounded-square badge (`RoundedCornerShape(9.dp)`), `badgeFill` + 1 dp `edge` border, glyph at 0.58×size tinted `hue.color` | n/a |
| `Panel` (`Overview.kt:491`) | new `accentEdge: Color? = null` passed to `HudCard`; gives DevLoop's 14 `Panel` uses stripes at no cost | none, as today |
| `HudCard(accentEdge)` (`SciFiUi.kt`) | no API change; identity call sites pass `hue.color` in place of `Palette.accent` | unchanged |
| `SectionHeader` (`SciFiUi.kt`) | new `hue: Color = Palette.accent` for the 3×12 dp bar | accent, as today |
| `GlassTabs` (`Chrome.kt`) | new `hues: List<Color?> = emptyList()`; the selected item uses hue fill (`badgeFill` alpha), hue border at 0.45 and hue icon tint; unselected stays muted (calm) | accent, as today |
| `GlassChip` (`Glass.kt`) | new `hue: Color? = null`; when unselected the border is the hue at 0.30 instead of `Hairline`; the caller tints the leading icon with the same hue; the selected state is unchanged (accent) | Hairline |
| `GlassIconButton` (`Glass.kt`) | new `hue: Color? = null`, tinting the icon only; the `accent = true` fill is unchanged | `Palette.text` |
| `QuickActionPill` (`Overview.kt`, private) | new `hue: Color` tinting the icon, with the hue at 0.30 as the border | n/a (all callers pass one) |
| Settings `Group` (`SettingsSheet.kt`) | new `hue: FeatureHue?`; 1 dp border with `edge`; provides `LocalFeatureHue` to its content | no border |
| Settings `Toggle` (`SettingsSheet.kt`) | the 24 dp icon + 14 dp end padding becomes `FeatureIcon(28.dp)` + 10 dp padding (same 38 dp), hue from `LocalFeatureHue.current`, falling back to accent tint without a badge; the switch colours are unchanged | accent tint as today |
| `TailnetSettings.kt` `Toggle` call | none; it inherits the Network→Tailnet hue from its `Group` | |

Per screen. Only identity colours change. Every `tone`, `statusTone`, `Level` and `Palette.bad/warn/good`
status use stays.

- **Home bar** (`Home.kt:1057`): add one line, `hues = bar.map { it.hue?.color }`. Nothing else in Home.
- **Hub** (`HubScreen.kt`):
  - Tab hues from `HubTab.hue`.
  - The dispatch rocket tint changes from `Palette.good` to `Tasks` (indigo).
  - Add/refresh/theme/settings icons stay as they are.
- **Overview** (`Overview.kt`):
  - `QuickActionPill` hues:
    - dispatch→Tasks, new agent→Agents, chat→Chat, terminal→Terminal
    - browser/changes/reports/dev tools/pc control/cleanup→`AppFeature.hue`
    - activity→DevLoop, clipboard→PcControl
    - quick switch/refresh→General
  - `HudCard(accentEdge = Palette.accent)` at 152/325/370 takes the hue of the card's content: queue→Tasks, agent mix→Agents, usage→Monitor. The implementer confirms each by reading.
- **Monitor (Hub System)** (`MonitorTab.kt`, `MachineDetailSheet.kt`, `Health.kt`): accent edges and
  accent icon tints→Monitor; `edge`/`statusTone` stay.
- **Tasks** (`TasksTab.kt`, `DispatchTracker.kt`, `AgentTasks.kt`):
  - Accent and good identity edges→Tasks.
  - Task-state colours (`AgentTasks.kt:92-94`) stay as status.
  - The chat link icon in `DispatchTracker.kt:206`→Chat.
- **Agents** (`Fleet.kt`, `AgentsTab.kt`): agent identity icons→Agents, the chat link icon
  (`Fleet.kt:349`)→Chat. Keep `AgentsTab.kt` to tint arguments only; other branches edit it.
- **Chat** (`ChatTab.kt:905`): card edge→Chat.
- **PC control** (`PcControlScreen.kt`):
  - Header Computer icon (216)→`FeatureIcon(PcControl)` inside the existing slot.
  - Cards 244/381→PcControl.
  - Split right/down and new tab chips→Terminal, palette/search and swap→PcControl.
  - Settings/theme chips and the notifications chip (488, was `warn`)→General.
  - Back/forward and clipboard chips stay muted.
- **Dev loop** (`DevLoopScreen.kt`, `DevLoopPanels.kt`):
  - Section identity icons and `Panel(accentEdge)`→DevLoop.
  - The 9 `Palette.bad` uses are status or destructive and stay.
- **Cleanup** (`CleanupScreen.kt`, `CleanupVisuals.kt`):
  - Header and identity icons→Cleanup.
  - The delete buttons (290, 325) stay `Palette.bad`.
- **Tailnet**: `Tailnet.kt` has no icons or identity colours, so Tailscale blue lands on the Settings
  Network group (badge + border, inherited by `TailnetSettings.kt`'s `Toggle`) and on the Browser quick
  action. Error and warn text stays status.
- **Studio** (`UiStudio.kt`):
  - Card edges 75/96→General.
  - The theme picker is unchanged apart from the list order.
- **Destructive audit** (P4): grep close, delete, remove, cancel, kill and stop actions. Any action whose
  confirm label or icon is not yet `Palette.bad` gets it (a TextButton label in `Palette.bad`, a filled
  button in `bad` with `theme.on(bad)`). Every change is listed in this plan with file:line.

Restraint rules, so the UI does not get noisy:

- Badges appear only in Settings rows and screen-header identity icons (PC control, Cleanup, DevLoop
  section headers where the slot fits). Everywhere else the treatment is tint plus card edge.
- At most one badge per row.
- Hue never colours body text.
- Unselected tabs and nav icons stay muted.
- Card stripes stay gated by `UiPrefs.hudAccents`.
- Badges and tints are icon treatment and show either way.

Tablets get the same components with no structural change.

## Contrast (unit tests)

Thresholds:

- 3:1 for icon glyphs and graphics (WCAG 1.4.11).
- 4.5:1 for text: chip labels on a hue-tinted fill, and content on a hue fill. Content on a `bad` fill
  is held to 4.0 (Nord measures 4.09), and the test asserts that floor.

The script check (Python, WCAG formula) found:

- The dark column on dark themes and the light column on Tactical Light are at least 3:1 against canvas,
  card, raised and the composited badge fill everywhere except Nord `raised`: Chat 2.95, Tasks 2.74.
  The `on()` guard fixes those.
- `theme.on(hue)` is at least 4.5:1 for every hue on every theme.

`android/app/src/test/java/io/github/thangvofastboy/ofa/remote/FeatureHueTest.kt` checks every
`THEMES × FeatureHue.entries × {canvas, card, raised}`, with no hard-coded counts:

- `contrastRatio(hue.on(t), hue.badgeFill(t, s)) >= 3.0`, and also against `s`.
- `contrastRatio(t.text, hue.badgeFill(t, s)) >= 4.5`.
- `contrastRatio(t.on(hue.on(t)), hue.on(t)) >= 4.5`.
- Hues resolved for one theme are pairwise distinct.
- `contrastRatio` against known pairs: white/black is 21, a colour against itself is 1.
- The first test is `contrastRatio(Color.White, Color.Black) == 21` (±0.01). It proves `luminance()`
  runs on the JVM.
- The guard: a synthetic dark theme with `raised = #4A4A4A`, where lerping toward text can reach 3:1,
  yields at least 3:1. A synthetic `#777777` surface, where 3:1 can't be reached, returns (no hang) the
  `t = 1` value.
- `contrastRatio(t.on(t.bad), t.bad) >= 4.0`.

`android/app/src/test/java/io/github/thangvofastboy/ofa/remote/ThemeModeTest.kt` checks:

- Every row of the migration table above, through `lookFrom(...)` and then `.theme(systemDark)`, for both
  `systemDark` values.
- `Look.pick`:
  - A dark theme in Dark mode sets the dark slot only.
  - A light theme in Dark mode sets the light slot and switches to Light.
  - A dark theme in Light mode switches to Dark.
  - Any theme in System mode sets its slot and keeps System.
- `ThemeMode` keys round-trip, and an unknown key falls through to migration.
- `isNight` for `UI_MODE_NIGHT_YES` (true), `UI_MODE_NIGHT_NO` (false), and an undefined value (true). The test inlines the constants (0x20, 0x10, 0x00), because `Configuration` is a stub on the JVM.
- The defaults' lightness: `DEFAULT_DARK` names a theme with `!isLight`, and `DEFAULT_LIGHT` one with
  `isLight`.
- `THEMES` keys are unique.
- AMOLED's canvas is `Color.Black`.
- AMOLED's text and muted are at least 4.5:1 on card and raised.
- AMOLED's `outlineVariant` composited over card is at least 1.25:1 against card. The old values give
  1.115 and fail; the new ones give 1.281.

## Risks

- **Mode written before a theme was picked.** A user who only sets the mode gets the default slots; that
  is covered by the migration table.
- **One custom accent serves both modes.** An accent picked on black can be weak on Tactical Light after
  Follow system flips. Default: keep one accent; filled content already uses `on()`. See the open
  questions.
- **Every user who never picked a theme flips to AMOLED.** This is intended. The release note should
  mention it.
- **Merge conflicts.** `ComputerTabs.kt` is untouched (mappings are extensions). `Home.kt` changes by one
  line. `AgentsTab.kt` changes only tint arguments.
- **Hue overlap.** The AMOLED accent (blue `#60A5FA`) equals Tailnet blue, so Overview and Tailnet look
  alike on AMOLED. They never sit side by side in one bar, so this is accepted.
- **Status overlap.** Agents green against `good` and Cleanup orange against `warn` are accepted user
  picks; see the hue table notes.
- **Noise.** The restraint rules above keep it in check. Final judgement is native QA.
- **Performance.** `FeatureHue.color` computes the guard on every read. It is a few float ops, so it is
  not cached. If profiling shows it, memoise per theme key (`shortcut:` comment).

## Verification

- Unit: `cd android && ./gradlew :app:testDebugUnitTest --tests 'io.github.thangvofastboy.ofa.remote.FeatureHueTest' --tests 'io.github.thangvofastboy.ofa.remote.ThemeModeTest'`
- Compile per task: `cd android && ./gradlew :app:compileDebugKotlin -q`
- Before handoff: `cd android && ./gradlew test assembleRelease -q`. Rust is untouched, so `just ci`
  isn't needed for this change, but `git diff --check` is.
- Native QA (user, on the APK built at the end):
  - Fresh install shows AMOLED.
  - An upgrade with a saved theme keeps it; a saved Tactical Light comes back as Light mode.
  - Follow system: toggle the system dark mode with the app open. The theme and the status and navigation
    bar icon colours switch without a restart, also in the chat bubble and the share sheet.
  - The UI Studio dark and light picks are each remembered across mode changes.
  - Check every theme incl. Tactical Light and Nord: tabs, settings toggles, quick actions, PC control
    chips, cleanup delete.
  - A tablet split view and a narrow phone.
  - TalkBack still reads icon descriptions (badges keep `contentDescription`).

## Open questions (with defaults)

1. Move AMOLED to the top of the picker? Default: yes.
2. Should Security and Notifications get their own hue? Default: no. Security uses General and
   Notifications uses Agents, because every free hue sits on `good`, `warn` or `bad`.
3. Badge shape: rounded square or circle? Default: rounded square (9 dp radius), which matches the app's
   rounded geometry better than a circle next to circular `GlassIconButton`s.
4. Should badges go beyond Settings rows and screen headers, for example on Overview cards and Fleet
   rows? Default: no. Tint and card edges carry the colour there, and that keeps sizes and noise down.
5. Add a second light theme (for example a warm "Paper")? Default: no. Tactical Light passes every
   contrast check, and one more theme can come later as a single `THEMES` entry.
6. When a theme of the other lightness is picked in a fixed mode, does the mode switch? Default: yes, so
   the pick is visible. In System mode it does not switch.
7. Should there be one custom accent per mode? Default: no, keep one accent.

## Phases

The Base sha is recorded per task when it is handed out.

### P1: theme model (mode, migration, AMOLED, default), hue table, strings (test first; serious: migrates saved prefs, feeds every screen)

| Task | Files | Work | Done when | Difficulty / severity | Do | Review |
|---|---|---|---|---|---|---|
| P1.T1 | `Theme.kt`, `UiPrefs.kt`, `values/strings.xml`, `values-vi/strings.xml`, `test/.../ThemeModeTest.kt` | Write the test first. Then: the AMOLED values and AMOLED to the top; `ThemeMode`, `Look`, `lookFrom`, `Look.pick`, `isNight`; `Palette` mode, slots, `systemDark`, `setMode`/`choose`/`reset`/`followSystem`; `resetDefaults` → `Palette.reset`; all new strings in both locales; `onError`/`onTertiary` set to `theme.on(...)`; the system-bar `LaunchedEffect` in `OfaTheme` | `ThemeModeTest` green; `grep -rn "THEMES.first()" remote/` prints nothing; every new string key in both locales; compile green | medium / serious (migrates saved prefs) | opus high | opus high + advisor |
| P1.T3 | `MainActivity.kt`, `Share.kt`, `ChatBubble.kt` | `Palette.followSystem(resources.configuration)` in `onCreate` before `setContent`, and an `onConfigurationChanged` override that calls it | compile green; `grep -c followSystem` gives 2 in each file | small / normal | sonnet medium | opus medium |
| P1.T2 | `FeatureHue.kt` (new), `test/.../FeatureHueTest.kt` | Write the test first. Then the enum, `contrastRatio`, `on`/`badgeFill`/`edge`/`color`, the `ComputerTab`/`HubTab`/`AppFeature` mappings and `FeatureIcon` | `FeatureHueTest` green; compile green | medium / serious | opus high | opus high + advisor |

T2 and T3 run after T1. T2's test iterates over the new `THEMES`, and T3 calls T1's API. T2 and T3 can
run in parallel with each other.

### P2: shared components (many callers; defaults keep every caller unchanged)

| Task | Files | Work | Done when | Difficulty / severity | Do | Review |
|---|---|---|---|---|---|---|
| P2.T1 | `SciFiUi.kt`, `Glass.kt`, `Chrome.kt`, `Overview.kt` (`Panel` signature only) | `SectionHeader.hue`, `GlassChip.hue`, `GlassIconButton.hue`, `GlassTabs.hues`, `Panel.accentEdge`, all defaulted; `ThemeDialog` split into dark and light groups | compile green; `git diff` touches no caller | small / serious (shared by many callers) | opus high | opus high + advisor |
| P2.T2 | `SettingsSheet.kt` | `LocalFeatureHue`, `Group(hue)`, the `SettingsSection` mapping, the `Toggle` badge, badges on the standalone section icons (347, 546, 571, 323), and the Appearance segmented row | compile green | medium / normal | sonnet medium | opus medium |

P2.T1 and P2.T2 can run in parallel: they touch different files, and the strings already exist from
P1.T1.

### P3: screen adoption (one task per file group, all parallel)

Each task: sonnet medium, review opus medium. Done when the compile is green and the remaining
`tint = Palette.accent` / `accentEdge = Palette.accent` in the files are only Overview identity uses or
are listed with a reason.

| Task | Files |
|---|---|
| P3.T1 | `HubScreen.kt` |
| P3.T2 | `Overview.kt` |
| P3.T3 | `PcControlScreen.kt` |
| P3.T4 | `DevLoopScreen.kt`, `DevLoopPanels.kt` |
| P3.T5 | `CleanupScreen.kt`, `CleanupVisuals.kt` |
| P3.T6 | `MonitorTab.kt`, `MachineDetailSheet.kt`, `Health.kt` |
| P3.T7 | `TasksTab.kt`, `DispatchTracker.kt`, `AgentTasks.kt` |
| P3.T8 | `ChatTab.kt`, `Fleet.kt`, `UiStudio.kt` (incl. the dark and light theme groups) |
| P3.T9 (last, minimal) | `Home.kt` (1 line), `AgentsTab.kt` (tint args only) |

### P4: destructive audit and sweep

| Task | Files | Work | Done when | Do | Review |
|---|---|---|---|---|---|
| P4.T1 | whatever the grep finds | The destructive audit above, plus one sweep for feature screens that still use accent for identity | the list recorded in this plan; `./gradlew test assembleRelease -q` green | sonnet medium | opus medium |

## Implementation log

The work was done sequentially by one agent, per the lead's instruction (no subagents).

### Deviations from the plan

- `GlassChip`, `GlassIconButton` and `GlassTabs` take `FeatureHue?` instead of `Color?`, so a component
  can use the hue's own border shade. `Home.kt` calls `hues = bar.map { it.hue }`.
- Badges use a translucent hue fill, `FeatureHue.tint`, so they composite over whatever surface they sit
  on. The tests check `badgeFill`, the same colour composited over canvas, card and raised.
- The Cleanup and DevLoop headers had no icon. A 30 dp badge was added before their title: the row's
  height is unchanged (its buttons are already 48 dp) and it is 38 dp wider.
- The PC control settings and theme chips stay muted, because General slate is almost the same colour.
  The UI Studio Settings and chat-bubble buttons keep the accent, because their label text is accent
  too.
- `DevLoopPanels.SectionCard` gets the DevLoop edge only when it has a title. Untitled list rows stay
  plain.
- The PC control header icon grew from 22 dp to a 30 dp badge, with the same 8 dp spacer, so the header is
  8 dp wider. Its height is unchanged.
- The Settings language row icon grew from 24 dp to a 28 dp badge next to one line of text, so that row is
  4 dp taller.
- Hue resolution is cached in a `ConcurrentHashMap`. The key is the hue plus the theme fields `on()`
  reads; the accent isn't one of them, so a custom accent adds no entries. The planned `shortcut:` comment
  is gone.
- `BubbleService` loads the look and follows the system mode itself, in `onCreate` and
  `onConfigurationChanged`.

### Review round 1: system bar fix

The activities used `SystemBarStyle.dark(TRANSPARENT)`. In activity 1.13, `EdgeToEdge.enable` adds a
hidden child view tagged with the `EdgeToEdgeImpl` to the decor view, and only when none is there yet.
That view's `onConfigurationChanged` re-runs the first call's setup runnable. A later `enableEdgeToEdge`
call therefore can't replace the style. Every configuration change (rotation, fold, font scale)
re-applied `dark`, which sets light icons, over the `OfaTheme` effect. This was checked with `javap` on
`EdgeToEdge.enable` and on the tagged view class `EdgeToEdge$enableEdgeToEdge$1$2`.

The fix: all three activities pass `followingBars()`, which is
`SystemBarStyle.auto(TRANSPARENT, TRANSPARENT) { !Palette.theme.isLight }`. The lambda is asked on every
setup, so the re-run follows the app theme. `Palette.load`/`followSystem` now run before
`enableEdgeToEdge`, so the first setup already sees the saved look. The `OfaTheme` effect still covers
theme changes that come without a configuration change.

Cost: `auto` has `nightMode == 0`, so `EdgeToEdgeApi29`/`Api35.setUp` call
`setNavigationBarContrastEnforced(true)`. On API 29+ with three-button navigation, the system draws its
translucent contrast scrim behind the buttons. Gesture navigation is unaffected, and API 26–28 keep a
transparent bar. This is the platform default for legibility and was accepted. A device check is still
needed.


### P4 destructive audit

Fixed:

- `HubScreen.kt` remove/approve confirm: the content colour is now `theme.on(fill)`. Before, it used
  `onPrimary` on a red or green fill.
- `OutboxBar.kt` "clear queued messages" confirm: now a `bad` fill with `theme.on(bad)`.
- `Changes.kt` "remove draft note" button: the label is now `bad`.

Already red, left as is:

- The Cleanup delete buttons.
- The agent task cancel buttons (`AgentTasks.kt:321`, `AgentTaskDetail.kt:284`).
- The `Home.kt` stop/forget/close confirm.
- The `SettingsSheet.kt` reset.

Not changed:

- **`Home.kt:1210` confirm button.** Its fill is already red or green, but the content colour is the
  default `onPrimary`. It was left alone to keep `Home.kt` minimal, because other branches are editing
  it. It is a follow-up: one `contentColor = Palette.theme.on(...)`.
- **Per-row trash icons** (`MonitorTab.kt:384`, `DispatchTracker.kt:140`, `Snippets.kt:126`,
  `DevLoopPanels.kt:431`, `Keys.kt:419`) stay muted. Red in every row would be noisy, and the red
  belongs on the confirmation step.

Remaining `tint = Palette.accent` in feature screens is selection or focus state (check marks, the
selected chip), send buttons, or the Overview / home identity. None is a feature identity.
