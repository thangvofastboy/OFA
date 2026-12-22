# Android tablet layout

Goal: tablets look right with the smallest change; phones in portrait (<600dp) unchanged.

1. Readable width, 720dp. `Readable { }` in `Wide.kt` measures the window and provides
   `LocalReadableGutter` = `readableGutter(width)` (never negative). Each list keeps its
   scroll container full width and adds the gutter through `readablePadding(...)`, so a
   swipe in the margin still scrolls; fixed headers and sticky bars pad by the gutter.
   Pair, a single scrolling column, uses `Modifier.readableWidth()` inside its scroll.
   Applied where each list/form/card screen is placed:
   Home (Overview, Workspaces, single-pane Agents, Changes, Cleanup, PC control, Dev loop),
   Hub (System, Tasks, Agents, Studio; the haze source stays full width), the task
   Changes dialog, and Pair. Not capped: terminal, Chat, Browser, the two-pane split.
   Overview stays one column (cap only).
2. Two-pane threshold. `isWide(widthDp, smallestDp)` stays pure: ≥840dp as before, or
   on a tablet (smallest width ≥600dp) from 780dp = 360dp list + 420dp terminal, so an
   800dp portrait tablet splits. A phone on its side keeps 840dp because rotation is
   allowed and only the smallest width tells a phone from a tablet. Tests: `WideTabletTest`.
   Accepted trade-off: on a 780–839dp tablet the Terminal tab also shows the split, and the
   Agents tab streams the terminal, as wide windows already do.
3. Sheets and dialogs. No change: Material3 1.5.0 caps `ModalBottomSheet` at 640dp
   (`BottomSheetDefaults.SheetMaxWidth`) and `AlertDialog` at the platform width; no call
   site overrides either. The lock screen stays full screen on purpose.
