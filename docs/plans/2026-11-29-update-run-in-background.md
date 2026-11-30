# Update dialogs: Run in background

Status: plan reviewed 2026-11-29 (advisor 3 rounds; last round fixes applied)
Path: full (5 code files; no stored data or protocol change)

## Goal and scope

Both update dialogs get a "Run in background" button. Pressing it closes the dialog while the update keeps going;
a status-bar chip shows progress, and a toast says when it finished or failed. The user asked for this on
2026-11-28, for both dialogs.

Today the work already survives closing either dialog: it is a `Page` of the shared menu overlay, and
`dismiss_menu` (`menu/chrome.rs:~45`) touches neither the updater nor the dependencies run.
- App Updates (`update_panel.rs`): the "herdr-updates" worker thread (`updater.rs:260`) owns the state;
  `Updater::poll` runs from `HerdrWindow::tick` (`window.rs:508`).
- Herdr and plugins (`dependencies_panel.rs`): `background_run::start` on the "ofa-dependencies" thread, its task kept
  on the window (`dependencies.task`). `herdr update` and plugin updates are headless subprocesses, never a terminal tab.

What is missing: nothing says so, nothing shows progress once the dialog is closed, and only a failed Herdr update
says anything when it ends (`dependencies_panel.rs:93-116`).

Automatic updating (`[updates] auto`, default on, `updater/auto.rs`) already runs without the dialog:
- The launch check presses Download, Install and Restart by itself.
- Hourly checks only download, then wait in Ready.

`[updates] herdr` and `extensions` (default on) start the Herdr and plugin updates at launch
(`auto_update_dependencies`). When a newer Herdr is out, the same launch step also opens the dialog
(`window/construct.rs:107-110`), while the update is already busy. That is the main case for this feature:
- The user sees "Updating Herdr…" with only "Later".
- They want to send it to the background and be told when it is done.

The other cases are a manual check or download in App Updates, and an update pressed in the dialog.

Out of scope:
- a Cancel on the chip (open the dialog for that)
- the right bar (an icon strip whose items each need a setting)
- OS notifications beyond what the toast path already does
- installs of missing tools, which run in a terminal tab by design

## Expected behaviour

- **App Updates, while a run is going:** a "Run in background" button sits beside the state's action button and
  closes the dialog.
  - It shows while `Updater::running()` is true, or while automatic updating still has a next step (see Design).
  - It is not shown once the update has settled, or in a state waiting for the user's click.
  - It is not shown in the QA preview (`update_preview`).
- **Herdr and plugins, while busy:** the "Later" button reads "Run in background", and still closes the dialog. `busy`
  is set only by the headless update runs (`dependencies_panel.rs:90`); a tool install goes to a terminal tab and
  never sets it. When not busy the button stays "Later".
- **Progress indicator while the dialog is closed:** a small chip shows a progress bar and a short label, such as
  "Updating OFA 42%", "Installing OFA…" or "Updating Herdr 2/3".
  - Clicking it reopens that dialog. Two runs at once give two chips.
  - It shows for Downloading, Installing and Upgrading, and for a busy Herdr run, whatever started them, including
    automatic updating.
  - A plain Checking shows only when the user sent it to the background, so hourly checks do not blink in the bar.
  - It sits in the status bar, beside the autopilot chip and the version pill (user choice 2026-11-29).
- **End toast:** when a run the user sent to the background ends, a toast says what happened.
  - "Update available: <version>" for Available, and "Ready to install" for Ready.
  - "OFA updated; restart to finish" for Restart.
  - "OFA is up to date" for Current or Idle after a backgrounded check.
  - For a Herdr run, the action's own message (`Ok(message)`, the text the dialog shows), e.g. "Herdr is updated.
    Restart the Herdr daemon to run the new version."
  - "Update failed: <reason>" for Error or Herdr failure.
- **When a Herdr run ends:**

  | Backgrounded | Outcome | Another menu open | Result |
  |---|---|---|---|
  | yes | success | either | toast with the action's message |
  | yes | failure | no | toast "Update failed: <reason>"; the dialog is not reopened, since the user chose to send it away |
  | yes | failure | yes | toast (queued until the menu closes) |
  | no | success | either | nothing, as today |
  | no | failure | no | reopen the dialog, as today |
  | no | failure | yes | 2 s flash, as today |
  | dialog still open | any | no | the dialog shows the result, as today |

- **No toast without the button:** runs the user did not send to the background stay as quiet as today. This covers
  automatic updating and the launch Herdr update.

## Design

- **`window/update_chip.rs` (new):** `render_update_chips(&self, cx)` reads `self.updater.state()` and
  `self.dependencies.{busy, steps}`, reusing `update_progress` / `progress::bar` and
  `dependencies_panel::busy_line`. A chip shows only while its page is not the open `menu::Page`.
  - Style: `status_pill`, following the autopilot chip (`autopilot/chip.rs`).
  - Wired in `window/status_bar.rs` beside the other chips.
- **Background flags:** `HerdrWindow` gains `update_background: bool` and `dependencies_background: bool`.
  - They are set only by the buttons, and cleared when the run ends or its dialog is opened again.
  - The toast fires only when the flag is set at the end. So a run whose dialog was merely dismissed with Escape still
    ends silently, as today.
- **App Updates end detection:** two predicates live in `updater`, each an exhaustive match on `State`, and are used
  by the button, the chip and the toast alike.
  - `Updater::running()` is true for Checking, Downloading, Installing, Upgrading, Cancelling and Restarting.
  - `Updater::settled()` is `!running() && !(self.auto && auto::step(state, self.launch).is_some())`.
    - `auto::step` ignores `self.auto`, so the check has to be in the expression.
    - With auto off, Available settles at once.
    - With auto on, Available is not settled (auto presses Download), and at launch neither are Ready, Homebrew or
      Restart.
  - The state-to-toast text is an exhaustive match on `State`. Homebrew gives "Update ready to install with Homebrew".
    Disabled gives no toast.
  - In `tick` after `updater.poll()`, the first time `settled()` becomes true with `update_background` set, the
    matching toast shows and the flag clears. Restarting ends the app, so it gives no toast.
  - Tests cover auto on and off, and `launch` true and false.
  - The toast goes through `local_transfer_notice` (`window/images.rs:60`).
  - The task checks that `endpoints[selected_endpoint]` always exists (the local endpoint) or guards it.
- **Herdr end:** the body of the `watch` callback (`dependencies_panel.rs:93-116`) moves into
  `HerdrWindow::finish_dependency_action(outcome, window, cx)`, which follows the table in Expected behaviour.
- **Test seams:** no test starts a real run.
  - The launch check returns early under `cfg!(test)`, and `RUNNING` is one slot per process, so parallel tests that
    start a real run collide. That is how the drawer tests became flaky.
  - Tests call `finish_dependency_action` with a made-up outcome.
  - The updater side is a pure function `update_notice(previous: &State, state: &State, auto: bool, launch: bool,
    background: bool) -> Option<Notice>`, tested without a worker.
- **Not edited:** `advance_auto`, the updater worker and its state transitions. Only the read-only predicates are added
  in `updater`.
- **Toast visibility:** toasts queue behind an open menu (`tick_toasts(menu.page.is_some())`), so a toast that fires
  while another page is open shows when it closes.
- **Strings:** all new strings go in `i18n/vi/window.tsv` (or the file the update strings live in).
- **No new control command:** `ofa` already reports the updater's state (`control/server/settings/services.rs`).
  The background flag is UI-only and adds nothing an agent needs.
- **Herdr result:** stays untyped. The action returns `Result<String>`, and the toast body is that message, so a
  plugin round that changed nothing says what the dialog would have said, never a made-up "updated".

## Risks

- The chip must never offer Cancel during Upgrading or Restarting, where `Updater::cancel` is a no-op
  (`updater.rs:402`). It only reopens the dialog.
- Secondary windows have `Updater::secondary()` (Disabled), so only the first window shows the OFA chip. The
  dependencies run is process-wide (`RUNNING` slot), but its `Dialog` lives per window; the chip shows in the window
  that started it.
- Status bar width: the chips must truncate on narrow windows and never push the version pill out.
- File sizes: `update_panel.rs`, `dependencies_panel.rs` and `window.rs` grow slightly; the chip lives in its own file.
- Several windows: every window opens the dialog for a newer Herdr, but only the first one's run is busy
  (`AUTO_UPDATE_STARTED`). A second window shows "Later", and its Update button answers "already running in another
  window". It shows no chip and no "Run in background", which is correct, since it has no run.

## Testing

- Pure tests for `running`, `settled` and `update_notice` over every `State`, with auto on and off and `launch` true
  and false.
- Headless GPUI tests in new files, none starting a real run:
  - The button appears only while running or not settled, and closes the dialog.
  - The chip shows only when the dialog is closed, and its click reopens the right page.
  - `finish_dependency_action` follows every row of the table.
  - Exactly one toast per backgrounded run, and none without the flag.
- Gates: `just format`, `just ci`, `just lint-linux`.
- Native QA: a real check and download in background, a Herdr update in background, a narrow window, light and dark.

## Open questions

- None. The progress location was settled on 2026-11-29: the status bar, replacing the earlier "right bar" pick, which
  the user changed once shown that the right bar is a setting-backed icon strip.

## Phases

| Id | Files | Work | Critical | Worker | Reviewer |
|---|---|---|---|---|---|
| P1.T1 | updater.rs + updater/auto.rs (read-only predicates, `update_notice`), update_chip.rs (new), status_bar.rs, update_panel.rs, dependencies_panel.rs, window.rs, i18n, tests in new files | everything above; done when `cargo test -p ofa --locked` and clippy `-D warnings` are green | no (new logic across ~7 files) | opus medium | opus high |
