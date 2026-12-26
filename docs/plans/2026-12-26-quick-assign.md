Status: plan drafted 2026-12-26 (Path: fast)

# Plan: quick "Assign task" button (phone header and PC tab row)

**What "assign task" already is.** On the phone it is `DispatchSheet(payload = DispatchPayload.Custom())`, the "Giao việc" sheet. Home opens it by setting `dispatchOpen = true`; the drawer's `DrawerEntry.AssignTask` goes through `actions.assignTask`. The Hub header already has the same quick button (`HubScreen.kt:557-560`: `RocketLaunch`, `R.string.dispatch_quick_action`, tint `FeatureHue.Tasks.color`).

On the PC, the PC item dialog (`orchestrator/view/dispatch.rs`, label "Dispatch") needs a picked item, so it cannot open empty. The only empty "brief → agent" flow is the `ofa task start` dialog, `OrchestratorView::open_task_start(TaskStartPrefill::default(), cx)` in `orchestrator/view/tasks/start.rs:184`. It already switches to the Tasks sub-tab, and the Tasks tab's "New task" button uses it. Reuse it; no new dialog.

### Phone (Android)
1. In `Home.kt`, header `actions` (around line 929), add before the Exit button: `IconButton(onClick = { dispatchOpen = true }, Modifier.size(headerBtnSize)) { Icon(Icons.Rounded.RocketLaunch, stringResource(R.string.dispatch_quick_action), Modifier.size(20.dp), tint = FeatureHue.Tasks.color) }`. The icon and tint match the Hub header.
2. Strings: reuse `dispatch_quick_action` ("Assign Task" / "Giao việc"). It is already in `values/` and `values-vi/`, so no new strings. Screen readers read the contentDescription; the header uses no tooltips anywhere, so add none.
3. Narrow phones: menu, title, meters (shown on narrow terminal/chat tabs), Bolt, Assign, Exit and ⋮ leave almost no room for the title at 360 dp. Add a pure function in `Chrome.kt`: `fun exitInHeader(widthDp: Int, termOrChat: Boolean) = widthDp >= WIDE_HEADER_DP || !termOrChat`. When it is false, drop the header Exit button; Exit is already the last ⋮ menu item. Assign stays visible at every width.
4. Test: a new `android/app/src/test/.../remote/HeaderActionsTest.kt` for `exitInHeader`: narrow plus terminal/chat gives false, wide gives true, and other tabs give true.

### PC (Rust/GPUI)
1. **Command.** Add `Command::AssignTask` in `controls.rs`:
   - `COMMANDS` entry `name: "assign_task", label: trk("Assign Task")`.
   - Add it to the "window runs them" match near line 883.
   - `controls/icon.rs`: `icons/play.svg`, which already means "run/start" (`ide-run-task`, Autopilot). There is no task icon; avoid `plus` (new tab) and `chart` (orchestrator).
   - `controls/tests.rs` expected table: `(AssignTask, &[])`, with no default binding so nothing conflicts. Users bind it in keybinds, and it shows in the palette.
   - Leave it out of `remote/desk.rs` `ALLOWED`, because the phone has its own sheet.
2. **Handler.** In `window/commands.rs`, `Command::AssignTask => { self.assign_task(window, cx); return; }`. Add `HerdrWindow::assign_task` to `orchestrator/tab/tasks.rs`: it calls the parent module's `open_orchestrator_with` (which handles the "Open a workspace first", local/SSH-only and no-folder flashes), then `if !view.has_dialog() { view.open_task_start(TaskStartPrefill::default(), cx) }`. If a dialog is already open, it only brings that tab forward and never replaces it, the same rule as `control/server/tasks.rs::start`. No new `ofa` CLI command is needed, because `ofa task start` already opens this dialog.
3. **Button.** In `window/tab_strip.rs::render_tab_strip`, after `.child(self.strip_room(ends, window))` and before `split-editor`, add `self.strip_button(slot, "assign-task", "icons/play.svg", cx, |this, _, w, cx| this.command(Command::AssignTask, w, cx)).tooltip(self.hint(tr("Assign Task")))`. Show it only on the rightmost group: pass `slot.index + 1 == count` from `window/render.rs:733` (count is already there). This puts it at the row's right corner, level with the tab list, and keeps split groups from showing duplicates.
   - `tab_strip.rs` is 970 lines and the cap is 1,000. If adding the button pushes it over, move `strip_button` and the trailing buttons into a new `window/tab_strip/buttons.rs` in the same change.
4. **i18n.** `i18n/vi/chrome.tsv`: `Assign Task\tGiao việc`, the same wording as the phone.

**Narrow windows, drag area, titlebar.** The button is `flex_none`, 30 px wide. `strip_room` is `flex_1 min_w_0` and the tab scroller shrinks or scrolls, so the button cannot be pushed out, the same as split/more today. When the strip stands in for the header (`ends` is Some), `strip_room` stays the drag area and the button sits after it. `strip_button` stops the mouse-down, so a click cannot start a window drag. With a bottom tab bar the button goes with the strip. If the rightmost group's strip is hidden, the button disappears; the palette entry still works.

### PC tests
New file `window/tab_strip/tests/assign_task.rs`, following `window/zen/tests/exit_button.rs`:
- (a) With a single group, `debug_bounds("assign-task")` exists and sits between the room and `split-editor`.
- (b) After a split, only the rightmost group's `g1-assign-task` is drawn.
- (c) Clicking it with the fixture's Socket target shows the "The orchestrator needs a local or SSH host" flash. That proves the click reaches `Command::AssignTask`.
- (d) A narrow window (`simulate_resize` to about 500 px) with 30 tabs: the button still lies inside the window.

In `orchestrator/view/tests/tasks.rs`, add a test that `assign_task` on a view that already has a dialog leaves that dialog unchanged.

Gates: `just ci`, then a native check of a narrow window and a header-merged strip.

### Risks
- Hit-testing: the group's capture handler still focuses the group on click. Split/more behave the same way, so this is acceptable.
- Crowded-strip tests measure from `new-tab`; their viewport widths change by 30 px. Re-check `window/tab_strip/tests.rs` around lines 154-260.
- `browser/view_tests/groups.rs` clicks `split-editor`; its position moves.
- The rightmost strip loses 30 px of room in the drag area/usage.

### Critical Files for Implementation
- /home/thangvo/Documents/Project/OFA/android/app/src/main/java/io/github/thangvofastboy/ofa/remote/Home.kt
- /home/thangvo/Documents/Project/OFA/android/app/src/main/java/io/github/thangvofastboy/ofa/remote/Chrome.kt
- /home/thangvo/Documents/Project/OFA/crates/ofa/src/window/tab_strip.rs (and /home/thangvo/Documents/Project/OFA/crates/ofa/src/window/render.rs:733)
- /home/thangvo/Documents/Project/OFA/crates/ofa/src/controls.rs (with controls/icon.rs, controls/tests.rs, window/commands.rs)
- /home/thangvo/Documents/Project/OFA/crates/ofa/src/orchestrator/tab/tasks.rs (reuses orchestrator/view/tasks/start.rs `open_task_start`)
