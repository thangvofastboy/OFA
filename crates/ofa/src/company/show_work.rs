//! Taking the user to a member's work from the activity chart: the
//! workspace whose branch their run is on, in the main window whose daemon
//! shows it, or, while no workspace shows that branch, the orchestrator of
//! the frontmost window, where the run and its timeline are listed.
use crate::{HerdrWindow, NavigationTarget};
use gpui::{App, WindowHandle};

impl HerdrWindow {
    /// The endpoint and workspace that show `branch`, the selected
    /// endpoint first.
    fn workspace_on(&self, branch: &str) -> Option<(String, String)> {
        let mut order = std::iter::once(self.selected_endpoint).chain(0..self.endpoints.len());
        order.find_map(|index| {
            let endpoint = self.endpoints.get(index)?;
            let live = if index == self.selected_endpoint {
                &self.live
            } else {
                &endpoint.live
            };
            let workspace = live
                .snapshot
                .as_deref()?
                .workspaces
                .iter()
                .find(|workspace| workspace.branch.as_deref() == Some(branch))?;
            Some((endpoint.id.clone(), workspace.workspace_id.clone()))
        })
    }
}

/// Shows the work on `branch`, or the frontmost window's orchestrator
/// without a branch or a workspace on it, and brings that window forward.
/// Run outside any window's update, as from `App::defer`: it updates the
/// main windows. False without a main window.
pub(crate) fn show_work(branch: Option<&str>, cx: &mut App) -> bool {
    let windows = crate::autopilot::windows(cx);
    let found = branch.and_then(|branch| {
        windows.iter().find_map(|handle| {
            let place = handle.read(cx).ok()?.workspace_on(branch)?;
            Some((*handle, place))
        })
    });
    // A window whose menu is open keeps it, and only comes forward.
    let shown = match (found, windows.first()) {
        (Some((handle, (endpoint, workspace))), _) => handle
            .update(cx, |view, _, cx| {
                view.navigate_endpoint(&endpoint, NavigationTarget::Workspace(&workspace), cx);
            })
            .ok()
            .map(|()| handle),
        (None, Some(handle)) => handle
            .update(cx, |view, window, cx| view.open_orchestrator(window, cx))
            .ok()
            .map(|()| *handle),
        (None, None) => None,
    };
    shown.is_some_and(|handle| bring_forward(handle, cx))
}

fn bring_forward(handle: WindowHandle<HerdrWindow>, cx: &mut App) -> bool {
    cx.activate(true);
    handle
        .update(cx, |_, window, _| window.activate_window())
        .is_ok()
}

#[cfg(test)]
mod tests;
