//! Which actions a task and its tree offer, by state. The detail buttons,
//! the hover icons and the root strip read these lists; nothing else decides
//! what is shown. Pure, so it is table-tested without a window.

use crate::ledger::{Task, TaskState};

/// What the read knows of a task beyond its ledger row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    /// Its own agent is live in its pane.
    pub(crate) agent_live: bool,
    /// The pane its agent runs or ran in is still known.
    pub(crate) has_pane: bool,
    /// It ran on this machine, so its worktree can be reviewed here.
    pub(crate) local: bool,
    /// A re-run of it exists already.
    pub(crate) retried: bool,
}

/// What can be done to one task, in the order its buttons are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TaskAction {
    Approve,
    Deny,
    OpenPane,
    Review,
    Message,
    /// On a sub-task, a re-run; on a root, the start dialog prefilled.
    Retry,
    Cancel,
}

/// What can be done to a whole tree from its root, in drawing order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TreeAction {
    EditLimits,
    Pause,
    Resume,
    /// Clean up worktrees, with the removable rows the last scan of the
    /// root found; 0 when none was found or none ran, drawn without a count
    /// (the dialog scans).
    Tidy(usize),
    CancelTree,
}

/// The actions `task` offers in its state.
pub(crate) fn task_actions(task: &Task, facts: &Facts) -> Vec<TaskAction> {
    use TaskState::*;
    let state = task.state;
    let root = task.parent_id.is_none();
    let mut actions = Vec::new();
    if state == AwaitingApproval {
        actions.extend([TaskAction::Approve, TaskAction::Deny]);
    }
    if facts.has_pane
        && matches!(
            state,
            Starting | Running | Done | Failed | FinishedUnreported
        )
    {
        actions.push(TaskAction::OpenPane);
    }
    if task.worktree.is_some()
        && facts.local
        && matches!(
            state,
            Running | Done | Failed | FinishedUnreported | Cancelled | Denied
        )
    {
        actions.push(TaskAction::Review);
    }
    // The user decided: a message goes only to a running task's own agent.
    if state == Running && facts.agent_live {
        actions.push(TaskAction::Message);
    }
    // A root is never re-run in place, so `retried` does not apply to it.
    if matches!(state, Failed | FinishedUnreported | Cancelled) && (root || !facts.retried) {
        actions.push(TaskAction::Retry);
    }
    if !state.is_terminal() {
        actions.push(TaskAction::Cancel);
    }
    actions
}

/// The actions `root`'s tree offers. `tidy` is the last worktree scan's
/// count of removable rows for this root, 0 when it was not scanned.
pub(crate) fn tree_actions(root: &Task, paused: bool, tidy: usize) -> Vec<TreeAction> {
    let open = !root.state.is_terminal();
    let mut actions = Vec::new();
    if open {
        actions.push(TreeAction::EditLimits);
        actions.push(if paused {
            TreeAction::Resume
        } else {
            TreeAction::Pause
        });
    }
    actions.push(TreeAction::Tidy(tidy));
    if open {
        actions.push(TreeAction::CancelTree);
    }
    actions
}
