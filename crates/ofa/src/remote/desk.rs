//! What the phone does to the computer's window beyond the focused terminal:
//! switch to a workspace, tab or agent pane, open a workspace, tab or split,
//! and type into an agent's pane without moving focus. Each goes through the
//! window's own path, as the sidebar, a shortcut or the keyboard would, and
//! accepts only ids the window's current connection knows. UI thread only.
use super::{
    api::{Failure, Image, ImageKind},
    terminal::{self, Input},
};
use crate::{
    controls::Command,
    i18n::tr,
    navigation::{NavigationTarget, OwnedNavigationTarget},
    terminal::InputTarget,
};
use gpui::App;
use herdr_client::protocol::ClientShellSnapshot;
use serde_json::{Value, json};
use std::path::PathBuf;

mod claude;

pub(crate) use claude::claude;
pub(crate) use claude::step as claude_step;

/// Safe, non-destructive commands a phone may run on the computer's window:
/// navigation, splits, tabs, layout toggles, panels, and display settings.
/// Destructive actions (`close_*`, `remove_worktree`, `detach`, `quit`) stay off.
pub(crate) const ALLOWED: &[(&str, Command)] = &[
    // keep-sorted start
    ("app_processes", Command::AppProcesses),
    ("back", Command::Back),
    ("clear_pane", Command::ClearPane),
    ("cycle_windows", Command::CycleWindows),
    ("decrease_font_size", Command::DecreaseFontSize),
    ("devices_overview", Command::DevicesOverview),
    ("find", Command::Find),
    ("find_in_files", Command::FindInFiles),
    ("focus_down", Command::FocusDown),
    ("focus_left", Command::FocusLeft),
    ("focus_right", Command::FocusRight),
    ("focus_up", Command::FocusUp),
    ("forward", Command::Forward),
    ("go_to_file", Command::GoToFile),
    ("go_to_symbol", Command::GoToSymbol),
    ("increase_font_size", Command::IncreaseFontSize),
    ("keybindings", Command::Keybinds),
    ("last_pane", Command::LastPane),
    ("logs", Command::Logs),
    ("move_tab_next", Command::MoveTabNext),
    ("move_tab_previous", Command::MoveTabPrevious),
    ("new_browser_tab", Command::NewBrowserTab),
    ("new_window", Command::NewWindow),
    ("new_worktree", Command::NewWorktree),
    ("next_agent", Command::NextAgent),
    ("next_pane", Command::NextPane),
    ("next_tab", Command::NextTab),
    ("next_workspace", Command::NextWorkspace),
    ("open_orchestrator", Command::OpenOrchestrator),
    ("open_worktree", Command::OpenWorktree),
    ("palette", Command::Palette),
    ("previous_agent", Command::PreviousAgent),
    ("previous_pane", Command::PreviousPane),
    ("previous_tab", Command::PreviousTab),
    ("previous_workspace", Command::PreviousWorkspace),
    ("reconnect", Command::Reconnect),
    ("reload_config", Command::ReloadConfig),
    ("reopen_closed_tab", Command::ReopenClosedTab),
    ("reset_font_size", Command::ResetFontSize),
    ("resize_down", Command::ResizeDown),
    ("resize_left", Command::ResizeLeft),
    ("resize_right", Command::ResizeRight),
    ("resize_up", Command::ResizeUp),
    ("resume_palette", Command::ResumePalette),
    ("sessions", Command::Sessions),
    ("settings", Command::Settings),
    ("split_down", Command::SplitDown),
    ("split_editor", Command::SplitEditor),
    ("split_right", Command::SplitRight),
    ("swap_down", Command::SwapDown),
    ("swap_left", Command::SwapLeft),
    ("swap_right", Command::SwapRight),
    ("swap_up", Command::SwapUp),
    ("tab", Command::Tab),
    ("themes", Command::Themes),
    ("toggle_explorer", Command::ToggleExplorer),
    ("toggle_full_screen", Command::ToggleFullScreen),
    ("toggle_ide_mode", Command::ToggleIdeMode),
    ("toggle_interface", Command::ToggleInterface),
    ("toggle_sidebar", Command::ToggleSidebar),
    ("toggle_status_bar", Command::ToggleStatusBar),
    ("toggle_zen_mode", Command::ToggleZenMode),
    ("workspace", Command::Workspace),
    ("workspace_picker", Command::WorkspacePicker),
    ("worktree_notes", Command::WorktreeNotes),
    ("zoom", Command::Zoom),
    // keep-sorted end
];

/// The command a phone named, when it is one it may run.
/// Whether `command` runs before the user logs in: only what acts on Herdr's
/// panes, tabs and workspaces. Anything that opens a window, popup or dialog
/// on the computer waits, and so does a command added later until it is
/// listed here.
pub(crate) fn runs_before_login(command: Command) -> bool {
    BEFORE_LOGIN.contains(&command)
}

const BEFORE_LOGIN: &[Command] = &[
    // keep-sorted start
    Command::ClearPane,
    Command::FocusDown,
    Command::FocusLeft,
    Command::FocusRight,
    Command::FocusUp,
    Command::LastPane,
    Command::MoveTabNext,
    Command::MoveTabPrevious,
    Command::NextAgent,
    Command::NextPane,
    Command::NextTab,
    Command::NextWorkspace,
    Command::PreviousAgent,
    Command::PreviousPane,
    Command::PreviousTab,
    Command::PreviousWorkspace,
    Command::ReopenClosedTab,
    Command::ResizeDown,
    Command::ResizeLeft,
    Command::ResizeRight,
    Command::ResizeUp,
    Command::SplitDown,
    Command::SplitRight,
    Command::SwapDown,
    Command::SwapLeft,
    Command::SwapRight,
    Command::SwapUp,
    Command::Tab,
    Command::Workspace,
    Command::Zoom,
    // keep-sorted end
];

pub(crate) fn command(name: &str) -> Option<Command> {
    ALLOWED
        .iter()
        .find(|(allowed, _)| *allowed == name)
        .map(|(_, command)| *command)
}

/// What a call without `host_id` does when its id is on more than one host.
#[derive(Clone, Copy)]
pub(super) enum Repeated {
    /// Acts on the selected endpoint when it holds the id: typing and focus.
    PreferSelected,
    /// Refuses: closing or duplicating on the wrong host cannot be undone.
    Refuse,
}

/// Finds the enabled endpoint matching `host_id` (or, without one, the
/// endpoint whose snapshot satisfies `matches`, as `repeated` settles a tie).
pub(super) fn endpoint_for(
    view: &crate::window::HerdrWindow,
    host_id: Option<&str>,
    repeated: Repeated,
    matches: impl Fn(&ClientShellSnapshot) -> bool,
) -> Result<usize, Failure> {
    if let Some(host_id) = host_id {
        let index = view
            .endpoints
            .iter()
            .position(|endpoint| endpoint.enabled && endpoint.id == host_id)
            .ok_or_else(not_here)?;
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &view.endpoints[index].live
        };
        let snapshot = live.snapshot.as_deref().ok_or_else(not_connected)?;
        return if matches(snapshot) {
            Ok(index)
        } else {
            Err(not_here())
        };
    }
    let selected = view
        .endpoints
        .get(view.selected_endpoint)
        .filter(|endpoint| endpoint.enabled)
        .and(view.live.snapshot.as_deref());
    let selected_matches = selected
        .is_some_and(&matches)
        .then_some(view.selected_endpoint);
    if let (Repeated::PreferSelected, Some(index)) = (repeated, selected_matches) {
        return Ok(index);
    }
    let others = view
        .endpoints
        .iter()
        .enumerate()
        .filter(|(index, endpoint)| {
            *index != view.selected_endpoint
                && endpoint.enabled
                && endpoint.live.snapshot.as_deref().is_some_and(&matches)
        })
        .map(|(index, _)| index);
    if let Some(index) = single_match(selected_matches.into_iter().chain(others))? {
        return Ok(index);
    }
    if selected.is_none() {
        Err(not_connected())
    } else {
        Err(not_here())
    }
}

/// The one endpoint index in `matching`, if any. Tab and pane ids repeat
/// across hosts, so an id held by more than one is refused rather than acting
/// on whichever comes first: the phone must name the host.
pub(super) fn single_match(
    mut matching: impl Iterator<Item = usize>,
) -> Result<Option<usize>, Failure> {
    let first = matching.next();
    if matching.next().is_some() {
        return Err(Failure::Refused(
            tr("That id is on more than one device; name the device.").to_owned(),
        ));
    }
    Ok(first)
}

/// Switches the window to `target` on `host_id` (or whichever connected endpoint
/// holds it), switching the active device automatically when targeting another host.
pub(crate) fn navigate_on(
    cx: &mut App,
    target: OwnedNavigationTarget,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let index = endpoint_for(view, host_id, Repeated::PreferSelected, |snapshot| {
            knows(snapshot, &target)
        })?;
        let ok = if index == view.selected_endpoint {
            view.dispatch_navigation(target.as_deref(), cx)
        } else {
            let endpoint_id = view.endpoints[index].id.clone();
            view.navigate_endpoint(&endpoint_id, target.as_deref(), cx)
        };
        if !ok {
            return Err(not_connected());
        }
        Ok(json!({ "queued": true }))
    })
}

/// Renames the tab `tab_id` on `host_id` (or whichever enabled endpoint holds it)
/// with the daemon's `tab.rename`, supporting both local and remote SSH hosts.
pub(crate) fn rename_on(
    cx: &mut App,
    what: super::tab_rename::Renamed,
    id: &str,
    name: &str,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, _| {
        let index = endpoint_for(view, host_id, Repeated::PreferSelected, |snapshot| {
            what.holds(snapshot, id)
        })?;
        if index == view.selected_endpoint && !view.input_ready() {
            return Err(not_connected());
        }
        let endpoint = &view.endpoints[index];
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &endpoint.live
        };
        let snapshot = live.snapshot.as_deref().ok_or_else(not_connected)?;
        let handle = endpoint
            .connection
            .handle
            .as_ref()
            .ok_or_else(not_connected)?;
        handle
            .request(
                &snapshot.boot_id,
                what.method(),
                json!({ what.key(): id, "label": name }),
            )
            .map_err(queue_failure)?;
        Ok(json!({ "queued": true }))
    })
}

/// Starts a new worktree of `workspace`'s repository, as the New worktree
/// dialog would, on the window's selected host.
pub(crate) fn new_worktree(cx: &mut App, workspace: &str, branch: &str) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let label = view
            .new_worktree_from(workspace, branch)
            .map_err(|error| match error {
                crate::Error::WorktreeCreation(crate::menu::CreationError::Busy) => Failure::Busy,
                error => Failure::Refused(error.to_string()),
            })?;
        cx.notify();
        Ok(json!({ "started": label }))
    })
}

/// Asks the window for its Clean up drawer, for the person at the computer to
/// review. See [`open_cleanup`] for what is checked.
pub(crate) fn ask_cleanup(cx: &mut App) -> Result<Value, Failure> {
    with_window(cx, open_cleanup)
}

/// Opens the Clean up drawer, which scans, only when the window shows this
/// machine's own session: the drawer's scan is of this machine, so it is the
/// same refusal as `ofa cleanup open`'s. An open drawer is left exactly as it
/// is, so a repeated ask is the same single pending request, and the reply's
/// `already_open` says so. Nothing here can remove a file: deleting stays
/// behind the drawer's own confirmation.
pub(super) fn open_cleanup(
    view: &mut crate::window::HerdrWindow,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<crate::window::HerdrWindow>,
) -> Result<Value, Failure> {
    if view.pr_origin() != Some(crate::pull_request::Origin::Local) {
        return Err(Failure::Refused(
            tr("Clean up scans this computer's own Herdr session, which this window does not show.")
                .to_owned(),
        ));
    }
    let already_open = view.control_open_cleanup(crate::window::ScanOrigin::Phone, window, cx);
    Ok(json!({ "asked": true, "already_open": already_open }))
}

/// A full queue is the app being busy and a gone connection or boot is the
/// window not being connected, both to retry; anything else is a refusal.
fn queue_failure(error: herdr_client::SendError) -> Failure {
    use herdr_client::SendError;
    match error {
        SendError::Full => Failure::Busy,
        SendError::Disconnected | SendError::MissingBootId | SendError::CommandBoot => {
            not_connected()
        }
        other => Failure::Refused(other.to_string()),
    }
}

/// Creates a new tab in the focused workspace (or the first workspace if none
/// is focused), optionally labelled `name`, and focuses it at once without
/// opening the desktop's name-prompt dialog.
pub(crate) fn create_tab(cx: &mut App, name: Option<&str>) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        if view.activation_deadline.is_some() {
            return Err(Failure::Busy);
        }
        let endpoint = view
            .endpoints
            .get(view.selected_endpoint)
            .ok_or_else(not_connected)?;
        if !endpoint.surface_requested() {
            return Err(not_connected());
        }
        let snapshot = view.live.snapshot.as_deref().ok_or_else(not_connected)?;
        let workspace = snapshot
            .focused_workspace_id
            .as_ref()
            .and_then(|id| snapshot.workspaces.iter().find(|w| &w.workspace_id == id))
            .or_else(|| snapshot.workspaces.first())
            .ok_or_else(not_connected)?;
        let handle = endpoint
            .connection
            .handle
            .as_ref()
            .ok_or_else(not_connected)?;
        let mut params = json!({
            "workspace_id": workspace.workspace_id,
            "focus": true,
        });
        if let Some(name) = name {
            params["label"] = json!(name);
        }
        handle
            .request(&snapshot.boot_id, herdr_client::Method::TabCreate, params)
            .map_err(queue_failure)?;
        view.fence_focus_change(None);
        view.discard_composition(cx);
        cx.notify();
        Ok(json!({ "queued": true }))
    })
}

fn duplicate_label(raw: &str) -> String {
    const SUFFIX: &str = " (copy)";
    let max_prefix = super::tab_rename::MAX_TAB_NAME.saturating_sub(SUFFIX.chars().count());
    let prefix: String = raw.trim().chars().take(max_prefix).collect();
    format!("{prefix}{SUFFIX}")
}

/// Closes `tab_id` on `host_id` (or whichever enabled endpoint holds it).
pub(crate) fn close_tab_on(
    cx: &mut App,
    tab_id: &str,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let index = endpoint_for(view, host_id, Repeated::Refuse, |snapshot| {
            snapshot.tabs.iter().any(|tab| tab.tab_id == tab_id)
        })?;
        let endpoint = &view.endpoints[index];
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &endpoint.live
        };
        let snapshot = live.snapshot.as_deref().ok_or_else(not_connected)?;
        let was_focused =
            index == view.selected_endpoint && snapshot.focused_tab_id.as_deref() == Some(tab_id);
        let handle = endpoint
            .connection
            .handle
            .as_ref()
            .ok_or_else(not_connected)?;
        handle
            .request(
                &snapshot.boot_id,
                herdr_client::Method::TabClose,
                json!({ "tab_id": tab_id }),
            )
            .map_err(queue_failure)?;
        if was_focused {
            view.fence_focus_change(None);
            view.discard_composition(cx);
            cx.notify();
        }
        Ok(json!({ "queued": true }))
    })
}

/// Opens a new focused tab in the same workspace and cwd as `tab_id`.
pub(crate) fn duplicate_tab_on(
    cx: &mut App,
    tab_id: &str,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let index = endpoint_for(view, host_id, Repeated::Refuse, |snapshot| {
            snapshot.tabs.iter().any(|tab| tab.tab_id == tab_id)
        })?;
        let endpoint = &view.endpoints[index];
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &endpoint.live
        };
        let snapshot = live.snapshot.as_deref().ok_or_else(not_connected)?;
        let captured =
            crate::browser::ClosedHerdrTab::capture(snapshot, tab_id).ok_or_else(not_here)?;
        let mut params = json!({
            "workspace_id": captured.workspace_id,
            "focus": true,
        });
        if let Some(cwd) = captured.cwd {
            params["cwd"] = json!(cwd);
        }
        if let Some(label) = captured.label {
            params["label"] = json!(duplicate_label(&label));
        }
        let handle = endpoint
            .connection
            .handle
            .as_ref()
            .ok_or_else(not_connected)?;
        handle
            .request(&snapshot.boot_id, herdr_client::Method::TabCreate, params)
            .map_err(queue_failure)?;
        if index == view.selected_endpoint {
            view.fence_focus_change(None);
            view.discard_composition(cx);
            cx.notify();
        }
        Ok(json!({ "queued": true }))
    })
}

/// Closes `pane_id` on `host_id` (or whichever enabled endpoint holds it).
pub(crate) fn close_pane_on(
    cx: &mut App,
    pane_id: &str,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let index = endpoint_for(view, host_id, Repeated::Refuse, |snapshot| {
            snapshot.panes.iter().any(|pane| pane.pane_id == pane_id)
        })?;
        let endpoint = &view.endpoints[index];
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &endpoint.live
        };
        let snapshot = live.snapshot.as_deref().ok_or_else(not_connected)?;
        let was_focused =
            index == view.selected_endpoint && snapshot.focused_pane_id.as_deref() == Some(pane_id);
        let handle = endpoint
            .connection
            .handle
            .as_ref()
            .ok_or_else(not_connected)?;
        handle
            .request(
                &snapshot.boot_id,
                herdr_client::Method::PaneClose,
                json!({ "pane_id": pane_id }),
            )
            .map_err(queue_failure)?;
        if was_focused {
            view.fence_focus_change(None);
            view.discard_composition(cx);
            cx.notify();
        }
        Ok(json!({ "queued": true }))
    })
}

/// Opens a new focused tab in the same workspace and cwd as `pane_id`.
pub(crate) fn duplicate_pane_on(
    cx: &mut App,
    pane_id: &str,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let index = endpoint_for(view, host_id, Repeated::Refuse, |snapshot| {
            snapshot.panes.iter().any(|pane| pane.pane_id == pane_id)
        })?;
        let endpoint = &view.endpoints[index];
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &endpoint.live
        };
        let snapshot = live.snapshot.as_deref().ok_or_else(not_connected)?;
        let pane = snapshot
            .panes
            .iter()
            .find(|pane| pane.pane_id == pane_id)
            .ok_or_else(not_here)?;
        let workspace_id = pane.workspace_id.clone();
        let cwd = pane
            .foreground_cwd
            .as_deref()
            .filter(|path| !path.is_empty())
            .or_else(|| pane.cwd.as_deref().filter(|path| !path.is_empty()))
            .map(str::to_owned);
        let label = snapshot
            .tabs
            .iter()
            .find(|tab| tab.tab_id == pane.tab_id && tab.workspace_id == pane.workspace_id)
            .filter(|tab| tab.custom_label && !tab.label.trim().is_empty())
            .map(|tab| duplicate_label(&tab.label));
        let mut params = json!({
            "workspace_id": workspace_id,
            "focus": true,
        });
        if let Some(cwd) = cwd {
            params["cwd"] = json!(cwd);
        }
        if let Some(label) = label {
            params["label"] = json!(label);
        }
        let handle = endpoint
            .connection
            .handle
            .as_ref()
            .ok_or_else(not_connected)?;
        handle
            .request(&snapshot.boot_id, herdr_client::Method::TabCreate, params)
            .map_err(queue_failure)?;
        if index == view.selected_endpoint {
            view.fence_focus_change(None);
            view.discard_composition(cx);
            cx.notify();
        }
        Ok(json!({ "queued": true, "workspace_id": workspace_id }))
    })
}

/// Pure window/UI/app commands run even when no daemon snapshot is active yet.
fn requires_daemon(command: Command) -> bool {
    !matches!(
        command,
        Command::AppProcesses
            | Command::CycleWindows
            | Command::DecreaseFontSize
            | Command::DevicesOverview
            | Command::Find
            | Command::FindInFiles
            | Command::GoToFile
            | Command::GoToSymbol
            | Command::IncreaseFontSize
            | Command::Keybinds
            | Command::Logs
            | Command::NewBrowserTab
            | Command::NewWindow
            | Command::OpenOrchestrator
            | Command::Palette
            | Command::Reconnect
            | Command::ReloadConfig
            | Command::ResetFontSize
            | Command::ResumePalette
            | Command::Sessions
            | Command::Settings
            | Command::SplitEditor
            | Command::Themes
            | Command::ToggleExplorer
            | Command::ToggleFullScreen
            | Command::ToggleIdeMode
            | Command::ToggleInterface
            | Command::ToggleSidebar
            | Command::ToggleStatusBar
            | Command::ToggleZenMode
            | Command::WorkspacePicker
            | Command::WorktreeNotes
    )
}

/// Runs `command` as its shortcut would, on the window's focused workspace.
/// Tab creation goes straight to [`create_tab`] so the desktop's name-prompt
/// dialog never blocks a phone request.
pub(crate) fn run(cx: &mut App, command: Command) -> Result<Value, Failure> {
    if command == Command::Tab {
        return create_tab(cx, None);
    }
    with_window(cx, |view, window, cx| {
        if requires_daemon(command) && view.live.snapshot.is_none() {
            return Err(not_connected());
        }
        view.command(command, window, cx);
        Ok(json!({ "queued": true }))
    })
}

/// Types `inputs`, in order and as one message, into the pane `pane_id` on
/// `host_id` (or whichever enabled endpoint holds it), leaving focus alone.
pub(crate) fn type_into_on(
    cx: &mut App,
    pane_id: &str,
    inputs: Vec<Input>,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, _| {
        let index = endpoint_for(view, host_id, Repeated::PreferSelected, |snapshot| {
            snapshot.panes.iter().any(|pane| pane.pane_id == pane_id)
        })?;
        let endpoint = &view.endpoints[index];
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &endpoint.live
        };
        let snapshot = live.snapshot.as_deref().ok_or_else(not_connected)?;
        let handle = endpoint
            .connection
            .handle
            .as_ref()
            .ok_or_else(not_connected)?;
        handle
            .send_input(
                &snapshot.boot_id,
                pane_id,
                inputs.into_iter().map(terminal::event),
            )
            .map_err(|error| Failure::Refused(error.to_string()))?;
        Ok(json!({ "queued": true }))
    })
}

/// Pastes the phone's picture into its pane, or the focused one, as the
/// computer's own image paste does.
pub(crate) fn send_image(cx: &mut App, image: Image) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let target = pane_target(view, image.pane)?;
        let format = match image.kind {
            ImageKind::Jpeg => gpui::ImageFormat::Jpeg,
            ImageKind::Png => gpui::ImageFormat::Png,
            ImageKind::Webp => gpui::ImageFormat::Webp,
        };
        if !view.paste_phone_image(target, format, image.bytes, cx) {
            return Err(Failure::Refused(
                tr("This connection does not take pictures.").to_owned(),
            ));
        }
        Ok(json!({ "queued": true }))
    })
}

/// Pastes the file at `path` into its pane, or the focused one, as dropping
/// it on the terminal does: its quoted path here, or a copy on a remote host.
pub(crate) fn paste_file(
    cx: &mut App,
    path: PathBuf,
    pane: Option<String>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let target = pane_target(view, pane)?;
        if !view.paste_files(target, &[path], cx) {
            return Err(not_connected());
        }
        Ok(json!({ "queued": true }))
    })
}

/// Whether the snapshot holds the workspace, tab or pane `target` names.
pub(crate) fn knows(snapshot: &ClientShellSnapshot, target: &OwnedNavigationTarget) -> bool {
    match target {
        NavigationTarget::Workspace(id) => {
            snapshot.workspaces.iter().any(|w| &w.workspace_id == id)
        }
        NavigationTarget::Tab(id) => snapshot.tabs.iter().any(|t| &t.tab_id == id),
        NavigationTarget::Pane(id) => snapshot.panes.iter().any(|p| &p.pane_id == id),
    }
}

/// The pane a picture or file goes to: `pane` when this connection knows it,
/// or the focused one.
fn pane_target(
    view: &crate::window::HerdrWindow,
    pane: Option<String>,
) -> Result<InputTarget, Failure> {
    let Some(pane) = pane else {
        return view.focused_input_target().ok_or_else(not_connected);
    };
    let known = view
        .live
        .snapshot
        .as_deref()
        .is_some_and(|snapshot| snapshot.panes.iter().any(|p| p.pane_id == pane));
    if known {
        Ok(InputTarget::Pane(pane))
    } else {
        Err(not_here())
    }
}

/// Runs `act` in the active OFA window.
pub(super) fn with_window<T>(
    cx: &mut App,
    act: impl FnOnce(
        &mut crate::window::HerdrWindow,
        &mut gpui::Window,
        &mut gpui::Context<crate::window::HerdrWindow>,
    ) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let handle = crate::autopilot::windows(cx)
        .into_iter()
        .next()
        .ok_or(Failure::Unavailable)?;
    handle.update(cx, act).unwrap_or(Err(Failure::Unavailable))
}

fn not_here() -> Failure {
    Failure::Refused(tr("That agent is not on this window's connection.").to_owned())
}

fn not_connected() -> Failure {
    Failure::Refused(tr("OFA is not connected to a terminal.").to_owned())
}
