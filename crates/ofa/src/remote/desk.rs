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

/// Switches the window to `target`, the way picking it in the sidebar does.
pub(crate) fn navigate(cx: &mut App, target: OwnedNavigationTarget) -> Result<Value, Failure> {
    with_window(cx, |view, _, cx| {
        let known = view
            .live
            .snapshot
            .as_deref()
            .is_some_and(|snapshot| knows(snapshot, &target));
        if !known {
            return Err(not_here());
        }
        if !view.dispatch_navigation(target.as_deref(), cx) {
            return Err(not_connected());
        }
        Ok(json!({ "queued": true }))
    })
}

/// Renames the tab `tab_id` with the daemon's `tab.rename`, as the tab menu's
/// Rename does. Only a tab of the window's current connection when that runs
/// on this machine: an SSH or WSL session is not the computer's own. The
/// request is queued, not acknowledged; the tab menu's result slot is left
/// alone so a rename open on the desk is not disturbed. The checks of the
/// window's connection (remote target, unknown tab, not ready) need a window
/// and are not covered by the route tests, which stub the app.
pub(crate) fn rename_tab(cx: &mut App, tab_id: &str, name: &str) -> Result<Value, Failure> {
    with_window(cx, |view, _, _| {
        let snapshot = view.live.snapshot.as_deref().ok_or_else(not_connected)?;
        let endpoint = view
            .endpoints
            .get(view.selected_endpoint)
            .ok_or_else(not_connected)?;
        if endpoint.connection.target.is_remote() {
            return Err(Failure::Refused(
                tr("Only this computer's own tabs can be renamed from the phone.").to_owned(),
            ));
        }
        if !snapshot.tabs.iter().any(|tab| tab.tab_id == tab_id) {
            return Err(Failure::Refused(
                tr("That tab is not on this window's connection.").to_owned(),
            ));
        }
        if !view.input_ready() {
            return Err(not_connected());
        }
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

/// Runs `command` as its shortcut would, on the window's focused workspace.
pub(crate) fn run(cx: &mut App, command: Command) -> Result<Value, Failure> {
    with_window(cx, |view, window, cx| {
        if view.live.snapshot.is_none() {
            return Err(not_connected());
        }
        view.command(command, window, cx);
        Ok(json!({ "queued": true }))
    })
}

/// Types `input` into the pane `pane_id`, wherever it is, leaving focus alone.
pub(crate) fn type_into(cx: &mut App, pane_id: &str, input: Input) -> Result<Value, Failure> {
    with_window(cx, |view, _, _| {
        let snapshot = view.live.snapshot.as_deref().ok_or_else(not_connected)?;
        if !snapshot.panes.iter().any(|pane| pane.pane_id == pane_id) {
            return Err(not_here());
        }
        let handle = view
            .endpoints
            .get(view.selected_endpoint)
            .and_then(|endpoint| endpoint.connection.handle.as_ref())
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
