# Android: choose the tabs, the notification target, and the features shown

## Goal

In the phone app's Settings (General), let the user:

- show or hide each tab of a computer's bottom bar (Overview, Workspaces, Agents, Terminal, Chat);
- choose whether tapping a notification opens Chat (today's behavior) or Terminal;
- show or hide the entry points of secondary screens (Web pages, Changes, Clean up,
  Reports, Dev Tools, PC Remote Control).

## Defaults

- Every tab and every feature is shown: the prefs store the *hidden* sets, so an
  upgrade or a future tab changes nothing.
- A notification tap opens Chat, as before.
- At least one tab stays shown: the toggle refuses to hide the last one, and the
  resolver shows every tab if the stored set somehow hides them all.
- A hidden tab is never the tab a computer opens on (default tab, notification, widget,
  Chat shortcut, Hub links): Home resolves it to the first shown tab, and drops the
  link's pane focus. The chat bubble is a terminal window and ignores hidden tabs. Hiding the
  tab you are on moves you to the first shown tab.

## Files

- `ComputerTabs.kt` (new, pure): `ComputerTab`, `NoticeOpens`, `AppFeature` enums and
  `visibleTabs`, `resolveTab`, `toggleTab`.
- `Settings.kt`: `hiddenTabs`, `noticeOpens`, `hiddenFeatures` in `Prefs` (load, setters,
  reset), stored as `hidden_tabs`, `notice_opens`, `hidden_features`.
- `Home.kt`: the tab state starts resolved and is re-resolved when the hidden set
  changes; the bar shows only shown tabs and maps bar positions to tab ids (ids and
  `GlassTabs` unchanged); ⋮ menu items gated per feature.
- `Overview.kt`: quick-action pills gated (Chat/Terminal pills by tab, others by feature).
- `AgentsTab.kt` (sidebar Web pages row), `TermActions.kt` (PC control item): gated.
- `widget/DeepLink.kt` + `MainActivity.kt`: `noticeLink` takes the tab to open; the
  intent still carries the `chat` marker, mapped at tap time so already-posted
  notifications follow the current setting. The marker check stays (exported activity).
- `SettingsSheet.kt`: one block in General: tab chips (the last shown one disabled),
  notification segmented row (a hidden tab's option disabled), feature chips.
- `ChatBubble.kt`: passes no hidden tabs, so the bubble opens on Terminal.
- `values/strings.xml`, `values-vi/strings.xml`: section labels.

## Rule for hidden tabs

Automatic moves never land on a hidden tab (start, notification, widget, shortcut,
rotation out of the wide layout, the jump after a dispatch). An explicit in-app "open
X" tap still opens a hidden tab's content and the bar then shows no selection: Chat's
open-Terminal button, the Progress card's open-Agents link, and opening an agent (which
shows the Terminal). In the wide layout Agents and Terminal share one split view, so
hiding either only removes its bar item.

## Not gated (contextual links keep working)

Health card's Clean up link, the Reports card's full-report link, Activity (pill and
the links in Terminal/Chat), the Clean up and Dev Tools launcher shortcuts, the Hub
machine sheet. (The Chat launcher shortcut opens a tab, so it resolves like any start.) Monitor and
Linear are Hub tabs, not a computer's, and are not covered.

## Tests

`ComputerTabsTest.kt` (new): bar tabs and positions, visible order, all-hidden fallback, resolve fallback,
toggle refuses the last tab, notification target mapping through `noticeLink`, enum
keys unique. Existing `AlertsNotificationsTest` keeps passing (default argument).

Commands: `cd android && ./gradlew testDebugUnitTest -q` and `./gradlew lintDebug -q`.
