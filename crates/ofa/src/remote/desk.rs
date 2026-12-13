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
    connection::ConnectionBridge,
    controls::Command,
    i18n::tr,
    navigation::{NavigationTarget, OwnedNavigationTarget},
    terminal::InputTarget,
};
use gpui::App;
use herdr_client::protocol::ClientShellSnapshot;
use serde_json::{Value, json};
use std::path::PathBuf;

/// The commands a phone may run: ones that open or move, never ones that close.
pub(crate) const ALLOWED: &[(&str, Command)] = &[
    // keep-sorted start
    ("next_tab", Command::NextTab),
    ("previous_tab", Command::PreviousTab),
    ("split_down", Command::SplitDown),
    ("split_right", Command::SplitRight),
    ("tab", Command::Tab),
    ("workspace", Command::Workspace),
    // keep-sorted end
];

/// The command a phone named, when it is one it may run.
pub(crate) fn command(name: &str) -> Option<Command> {
    ALLOWED
        .iter()
        .find(|(allowed, _)| *allowed == name)
        .map(|(_, command)| *command)
}

/// Finds the enabled endpoint matching `host_id` (or the selected endpoint
/// first, then any other enabled endpoint) whose snapshot satisfies `matches`.
fn endpoint_for(
    view: &crate::window::HerdrWindow,
    host_id: Option<&str>,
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
    if selected.is_some_and(&matches) {
        return Ok(view.selected_endpoint);
    }
    if let Some(index) = view
        .endpoints
        .iter()
        .enumerate()
        .position(|(index, endpoint)| {
            index != view.selected_endpoint
                && endpoint.enabled
                && endpoint.live.snapshot.as_deref().is_some_and(&matches)
        })
    {
        return Ok(index);
    }
    if selected.is_none() {
        Err(not_connected())
    } else {
        Err(not_here())
    }
}

/// Switches the window to `target` on `host_id` (or whichever connected endpoint
/// holds it), switching the active device automatically when targeting another host.
pub(crate) fn navigate_on(
    cx: &mut App,
    target: OwnedNavigationTarget,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let index = endpoint_for(view, host_id, |snapshot| knows(snapshot, &target))?;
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
pub(crate) fn rename_tab_on(
    cx: &mut App,
    tab_id: &str,
    name: &str,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, _| {
        let index = endpoint_for(view, host_id, |snapshot| {
            snapshot.tabs.iter().any(|tab| tab.tab_id == tab_id)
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
                herdr_client::Method::TabRename,
                json!({ "tab_id": tab_id, "label": name }),
            )
            .map_err(queue_failure)?;
        Ok(json!({ "queued": true }))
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
    let already_open = view.control_open_cleanup(window, cx);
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

/// Runs `command` as its shortcut would, on the window's focused workspace.
/// Tab creation goes straight to [`create_tab`] so the desktop's name-prompt
/// dialog never blocks a phone request.
pub(crate) fn run(cx: &mut App, command: Command) -> Result<Value, Failure> {
    if command == Command::Tab {
        return create_tab(cx, None);
    }
    with_window(cx, |view, window, cx| {
        if view.live.snapshot.is_none() {
            return Err(not_connected());
        }
        view.command(command, window, cx);
        Ok(json!({ "queued": true }))
    })
}

/// Types `input` into the pane `pane_id` on `host_id` (or whichever enabled
/// endpoint holds it), leaving focus alone.
pub(crate) fn type_into_on(
    cx: &mut App,
    pane_id: &str,
    input: Input,
    host_id: Option<&str>,
) -> Result<Value, Failure> {
    with_window(cx, |view, _, _| {
        let index = endpoint_for(view, host_id, |snapshot| {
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
        ConnectionBridge::send_input(
            handle,
            &snapshot.boot_id,
            &InputTarget::Pane(pane_id.to_owned()),
            terminal::event(input),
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
