# APK: switch computers from the header

Status: plan reviewed 2026-11-29 (advisor 2 rounds, no blocking issues)
Path: full (3 code files; no stored data or format change)

## Goal and scope

On the computer screen (`HomeScreen`, every tab including the terminal), tapping the computer's name in the header
opens a list of the paired computers. The current one is marked, and tapping another switches to it in place. Today
the name is plain text (`Chrome.kt:89`), and switching means Back to the computers list (`MainActivity.kt:154`).

Out of scope: online status of the other computers in the list (the All agents screen has it), reordering, and pairing
from the menu. "All computers…" goes to the existing list, where pairing lives.

Built on branch `feat/apk-view-prefs-new-tab` (commit `9c7b739c`, not yet merged). There the terminal view options
are stored by `TermLook`, so a switch keeps them: the new `HomeScreen` loads them again. Freeze and Find reset, as on
any new screen.

## Expected behaviour

- With 2 or more paired computers, the title shows a small ▾ after the name.
  - The title and its status line form one tap target, at least 48 dp tall: `Modifier.clickable(role = Role.Button,
    onClickLabel = "Switch computer")`.
  - TalkBack still reads the computer's name and address, plus "online" or "offline", since the dot is colour only. It
    then hints "double-tap to Switch computer" and states expanded or collapsed.
  - The ▾ has no content description.
  - On a narrow phone the name ellipsizes (`weight(1f, fill = false)`) and the ▾ stays visible.
- Tapping it opens a dropdown (`SaasMenu`, as the Actions menu uses):
  - One row per computer, in the same order as the computers list: its label and its origin, each one line with an
    ellipsis.
  - The current row uses the header's own title (`alias ?: company ?: name`), so the mark always matches what the
    header shows. Other rows use `label`.
  - The current computer has a check icon with the description "Current" and accent-coloured text, and its row is
    marked selected for TalkBack. The others are plain.
  - A divider, then "All computers…", which goes to the computers list.
- Tapping the current one just closes the menu. Tapping another closes it and opens that computer on the same tab the
  user was on (terminal stays terminal).
- With exactly 1 computer: no ▾, and a tap does nothing, as today.
- The chat bubble's `HomeScreen` gets an empty list, so it has no switcher.
- In Zen there is no header, so no switcher, as today.

## Design

- `MainActivity.kt`: pass `computers = servers` and `switchTo = { server, tab -> route = Route.Home(server,
  startTab = tab) }` to `HomeScreen`.
  - Build a fresh `Route.Home`, never `current.copy(server = …)`. A copied `focusPane` (a pane id of the old
    computer) or `launch` would carry over.
  - The `key(current.server.origin)` rebuilds the screen for the new computer.
  - The outbox is kept per origin.
- `Home.kt`: new parameters `computers: List<Server> = emptyList()` and `switchTo: (Server, Int) -> Unit = { _, _ -> }`,
  where the `Int` is the current tab. These are passed to `CompactHeader`.
- `Chrome.kt` `CompactHeader`: new optional `computers: ComputerMenu?`, a small class holding the rows, `current` (by
  origin) and `pick`. It is named apart from the agents' `QuickSwitcher` and the `switcher` parameter. When `computers` (the ComputerMenu) is non-null and `computers.size > 1`, the title Column becomes clickable with
  a `Role.Button` and the ▾ (`Icons.Rounded.ArrowDropDown`), and holds the dropdown.
- Strings: `switch_computer` ("Switch computer" / "Đổi máy tính") and `all_computers` ("All computers…" /
  "Tất cả máy tính…") in `values` and `values-vi`.

## Risks

- Switching rebuilds `HomeScreen`, as switching through the list already does today. The difference is that it is
  now one tap away, so these losses are easier to hit:
  - A half-typed draft in the input is lost. Nothing stores it per computer.
  - Work still running on the old computer is cancelled with the screen's scope. For example, New agent's "type
    `claude` after 1.5 s", or a long prompt being typed in pieces.
  - Browser and Changes close, and the new computer opens on the same tab underneath.

  The outbox keeps queued prompts. All of this is accepted and written in the release note.
- Stored data: no format change. Each switch updates the last-opened computer (`Store.opened`, `Store.kt:90`), which
  the chat bubble, the bubble service and Share use as their default, as when opening from the list.
- A token being re-read (`UNAVAILABLE_TOKEN`) is handled by the existing route logic.

## Testing

- JUnit: none of note; the logic is a list and a flag. One pure helper is tested: `computerRows(computers, current)`,
  which gives the label, the origin and the mark for each row.
- Gates: `cd android && ./gradlew testDebugUnitTest assembleRelease`.
- Manual on a phone:
  - 1 computer shows no ▾.
  - 2 or 3 computers: the right one is marked, a switch keeps the tab, and "All computers…" opens the list.
  - Long names ellipsize in the header and in the menu rows.
  - The terminal options (Wrap, hide input) survive a switch.
  - TalkBack reads the name, the state and the hint.
  - The chat bubble has no switcher.

## Phases

| Id | Files | Work | Critical | Worker | Reviewer |
|---|---|---|---|---|---|
| P1.T1 | Chrome.kt, Home.kt, MainActivity.kt, strings, test | everything above | no | session or sonnet medium | opus medium |
