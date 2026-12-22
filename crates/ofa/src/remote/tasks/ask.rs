//! Opening a task's dialog on the computer for the phone, on the UI thread.
//! The phone has no caller workspace, as `ofa task` does, so the window is
//! found by the root's repository. Only the worktree clean up asks this
//! way: the computer's dialog is where the user confirms a removal.
use super::Unasked;
use herdr_client::protocol::{ClientShellSnapshot, ClientShellWorkspace};

/// A root whose clean up dialog the phone asked for.
#[derive(Debug)]
pub(crate) struct Ask {
    pub(super) root: i64,
    /// The Git common directory the root was started in.
    pub(super) repo: String,
    /// The workspace the root's agent runs in, preferred when it is open.
    pub(super) workspace: Option<String>,
}

/// Opens `ask.root`'s worktree clean up dialog in the first window that
/// shows a workspace of its repository. Refused with `NoWindow` when none
/// does, and `WindowBusy` when its orchestrator shows another dialog.
pub(super) fn tidy(cx: &mut gpui::App, ask: &Ask) -> Result<(), Unasked> {
    for handle in crate::autopilot::windows(cx) {
        let opened = handle.update(cx, |view, window, cx| {
            let (workspace, checkout) = view
                .live
                .snapshot
                .as_deref()
                .and_then(|snapshot| workspace_of(snapshot, ask))?;
            let orchestrator = view
                .open_orchestrator_in(workspace, Some(checkout), window, cx)
                .and_then(|tab| view.orchestrators.get(&tab))
                .map(|tab| tab.view.clone())?;
            if orchestrator.read(cx).has_dialog() {
                return Some(Err(Unasked::WindowBusy));
            }
            let opened =
                orchestrator.update(cx, |view, cx| view.open_task_tidy_by_id(ask.root, cx));
            Some(if opened {
                Ok(())
            } else {
                Err(Unasked::WindowBusy)
            })
        });
        if let Ok(Some(opened)) = opened {
            return opened;
        }
    }
    Err(Unasked::NoWindow)
}

/// The id and directory of a workspace of `ask.repo` in `snapshot`: the
/// root's own workspace when it is there, else the first such workspace.
fn workspace_of(snapshot: &ClientShellSnapshot, ask: &Ask) -> Option<(String, String)> {
    let of_repo = |workspace: &&ClientShellWorkspace| {
        workspace
            .worktree
            .as_ref()
            .is_some_and(|tree| tree.key == ask.repo)
    };
    let mut found = snapshot.workspaces.iter().filter(of_repo);
    let own = found
        .clone()
        .find(|workspace| Some(&workspace.workspace_id) == ask.workspace.as_ref());
    own.or_else(|| found.next()).map(|workspace| {
        (
            workspace.workspace_id.clone(),
            workspace.new_workspace_cwd.clone(),
        )
    })
}
