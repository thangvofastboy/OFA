//! What the phone does to the computer's window beyond the focused terminal:
//! switch to a workspace, tab or agent pane, open a workspace, tab or split,
//! and type into an agent's pane without moving focus. Each goes through the
//! window's own path, as the sidebar, a shortcut or the keyboard would, and
//! accepts only ids the window's current connection knows. UI thread only.
use super::{
    api::Failure,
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

fn with_window<T>(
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
