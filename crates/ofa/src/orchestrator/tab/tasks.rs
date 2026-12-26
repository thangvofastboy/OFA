//! The Tasks tab: the dispatch hub's task trees in a tab of their own, one
//! per workspace, hosting an orchestrator view in its tasks-only mode.
//! Asked for again, the open one comes forward rather than a second.

use super::super::view::{OrchestratorView, TaskReview};
use crate::{
    HerdrWindow,
    browser::{Location, Scope, Store, TabId},
    i18n::tr,
    review::{Revision, Scope as ReviewScope},
    window::Flash,
};
use gpui::{prelude::*, *};

/// The workspace's Tasks tab, if it has one.
pub(super) fn existing_tasks_tab(scope: &Scope, workspace: &str, cx: &App) -> Option<TabId> {
    cx.try_global::<Store>().and_then(|store| {
        store
            .in_workspace(scope, workspace)
            .find(|tab| matches!(&tab.location, Some(Location::Tasks { .. })))
            .map(|tab| tab.id)
    })
}

impl HerdrWindow {
    /// Brings forward the focused workspace's orchestrator with an empty
    /// task start dialog, or with the dialog it already has open.
    pub(crate) fn assign_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_orchestrator_with(window, cx, OrchestratorView::open_blank_task_start);
    }

    /// Opens the focused workspace's Tasks tab, or brings back the one
    /// already open.
    #[cfg_attr(not(test), allow(dead_code, reason = "`ofa task open` calls it next"))]
    pub(crate) fn open_tasks_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabId> {
        let Some((_, workspace)) = self.browser_key() else {
            self.show_flash(Flash::warning(tr("Open a workspace first")), cx);
            return None;
        };
        let checkout = self.focused_checkout();
        self.open_tasks_tab_in(workspace, checkout, window, cx)
    }

    /// Opens workspace `workspace`'s Tasks tab, whose new root tasks start
    /// in the repository of `checkout`. Another workspace than the focused
    /// one is switched to, and its tab shows once it is. To show a task,
    /// call the tab's view's `show_task_by_id` next.
    pub(crate) fn open_tasks_tab_in(
        &mut self,
        workspace: String,
        checkout: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabId> {
        let id = self.orchestrator_tab_for(workspace.clone(), checkout, true, cx)?;
        self.bring_forward(id, &workspace, window, cx);
        Some(id)
    }

    /// Opens the Tasks tab of view `from`'s workspace on root task `root`.
    pub(super) fn open_tasks_tab_on(
        &mut self,
        from: TabId,
        root: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.orchestrator_view(from) else {
            return;
        };
        let (workspace, checkout) = {
            let view = view.read(cx);
            (view.workspace_id().to_owned(), view.checkout().to_owned())
        };
        let Some(id) = self.open_tasks_tab_in(workspace, Some(checkout), window, cx) else {
            return;
        };
        if let Some(tasks) = self.orchestrators.get(&id) {
            let tasks = tasks.view.clone();
            // A root the ledger no longer has leaves the tab as it was.
            tasks.update(cx, |tasks, cx| tasks.show_task_by_id(root, |_| {}, cx));
        }
    }

    /// Opens the review view `from` asked for of an agent task's worktree:
    /// in the task's workspace while Herdr lists it, else in the view's
    /// own, as after the task's last pane exited. It shows the changes
    /// against the commit the task started from, or the branch's base when
    /// that is unknown or unreadable.
    pub(super) fn open_task_review(
        &mut self,
        from: TabId,
        review: TaskReview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let listed = |workspace: &String| {
            self.live.snapshot.as_deref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|listed| listed.workspace_id == *workspace)
            })
        };
        let workspace = match review.workspace.filter(listed) {
            Some(workspace) => workspace,
            None => match self.orchestrator_view(from) {
                Some(view) => view.read(cx).workspace_id().to_owned(),
                None => return,
            },
        };
        let scope = review
            .base
            .as_deref()
            .and_then(|base| Revision::parse(base).ok())
            .map_or(ReviewScope::Branch, ReviewScope::Against);
        self.open_review_for(
            review.checkout,
            &workspace,
            review.agent.as_deref(),
            scope,
            window,
            cx,
        );
    }
}
