//! The Tasks tab's rows: each root's tree flattened depth first, children
//! oldest first, and the words and colors a task's state and reason show.
//! Pure, so it is tested without a window.

use super::super::look::{BLUE, CYAN, GREEN, MAGENTA, RED, YELLOW};
use crate::i18n::trk;
use crate::ledger::{Limits, Reason, Task, TaskState};
use std::collections::{HashMap, HashSet};

/// One root task's tree as the ledger keeps it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tree {
    /// The root's limits; `None` when the ledger has none for it.
    pub(crate) limits: Option<Limits>,
    /// Every task of the root, the root included, in id order.
    pub(crate) tasks: Vec<Task>,
}

/// One line of the tree: a task, by root and index in its root's `tasks`,
/// and how deep it sits under the root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) depth: usize,
    pub(crate) index: usize,
    pub(crate) tree: usize,
}

/// The rows of `trees`, each tree depth first from its root with children
/// oldest first. A task whose parent is not in its tree is listed under
/// the root, so nothing the ledger holds goes missing.
pub(crate) fn rows(trees: &[Tree]) -> Vec<Row> {
    let mut rows = Vec::new();
    for (tree_index, tree) in trees.iter().enumerate() {
        let Some(root) = tree.tasks.iter().position(|task| task.parent_id.is_none()) else {
            continue;
        };
        let known: HashMap<i64, usize> = tree
            .tasks
            .iter()
            .enumerate()
            .map(|(index, task)| (task.id, index))
            .collect();
        let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
        for (index, task) in tree.tasks.iter().enumerate() {
            let Some(parent) = task.parent_id else {
                continue;
            };
            let parent = known.get(&parent).copied().unwrap_or(root);
            children.entry(parent).or_default().push(index);
        }
        for list in children.values_mut() {
            list.sort_by_key(|&index| tree.tasks[index].id);
        }
        // Depth first; the stack holds children in reverse so the oldest
        // comes out first. A task is listed once even if the ledger held a
        // cycle, which it refuses to store.
        let mut listed = vec![false; tree.tasks.len()];
        let mut stack = vec![(root, 0)];
        while let Some((index, depth)) = stack.pop() {
            if std::mem::replace(&mut listed[index], true) {
                continue;
            }
            rows.push(Row {
                depth,
                index,
                tree: tree_index,
            });
            if let Some(list) = children.get(&index) {
                stack.extend(list.iter().rev().map(|&child| (child, depth + 1)));
            }
        }
    }
    rows
}

/// How many open tasks sit under task `id` in `tasks`, at any depth: the
/// ones a cancel of `id` cancels with it. Siblings and the rest of the
/// tree are not counted.
pub(crate) fn open_descendants(tasks: &[Task], id: i64) -> usize {
    let mut under = vec![id];
    let mut next = 0;
    let mut open = 0;
    while let Some(&parent) = under.get(next) {
        next += 1;
        for task in tasks.iter().filter(|task| task.parent_id == Some(parent)) {
            // The ledger refuses cycles; a task is still counted once.
            if under.contains(&task.id) {
                continue;
            }
            under.push(task.id);
            if !task.state.is_terminal() {
                open += 1;
            }
        }
    }
    open
}

/// The word a state shows.
pub(crate) fn state_label(state: TaskState) -> &'static str {
    match state {
        TaskState::Queued => trk("Queued"),
        TaskState::AwaitingApproval => trk("Needs approval"),
        TaskState::Starting => trk("Starting"),
        TaskState::Running => trk("Running"),
        TaskState::Done => trk("Done"),
        TaskState::Failed => trk("Failed"),
        TaskState::FinishedUnreported => trk("Ended without report"),
        TaskState::Cancelled => trk("Cancelled"),
        TaskState::Denied => trk("Denied"),
    }
}

/// The color of a state's badge, as a palette index.
pub(crate) fn state_hue(state: TaskState) -> usize {
    match state {
        TaskState::Queued | TaskState::Starting => BLUE,
        TaskState::AwaitingApproval => YELLOW,
        TaskState::Running => GREEN,
        TaskState::Done => CYAN,
        TaskState::Failed | TaskState::FinishedUnreported => RED,
        TaskState::Cancelled | TaskState::Denied => MAGENTA,
    }
}

/// Why a task waits, or why it ended, in words.
pub(crate) fn reason_label(reason: Reason) -> &'static str {
    match reason {
        Reason::DependencyFailed => trk("The task it waited on did not finish"),
        Reason::KindNotAllowed => trk("Its agent kind is not allowed"),
        Reason::LaunchLost => trk("Its agent never started"),
        Reason::MaxDepth => trk("Deeper than the depth limit"),
        Reason::MaxRunning => trk("Every running slot is taken"),
        Reason::MaxTotal => trk("The task limit is used up"),
        Reason::ParentEnded => trk("Its parent ended"),
        Reason::Paused => trk("Its tree is paused"),
        Reason::ProfileNotAllowed => trk("Claude profile not allowed"),
    }
}

/// `kind` or `kind:model`, as the role table writes an agent.
pub(crate) fn agent(task: &Task) -> String {
    match &task.model {
        Some(model) => format!("{}:{model}", task.kind),
        None => task.kind.clone(),
    }
}

/// How long `from` to `to` lasted: "45s", "12m", "3h", "2d".
pub(crate) fn elapsed(
    from: chrono::DateTime<chrono::Utc>,
    to: chrono::DateTime<chrono::Utc>,
) -> String {
    let seconds = (to - from).num_seconds().max(0);
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3_600 => format!("{}m", seconds / 60),
        3_600..86_400 => format!("{}h", seconds / 3_600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// Text from the ledger made safe to draw: control characters other than
/// line breaks and tabs dropped, and at most `max` characters, marked when
/// cut. Prompts and reports come from agents and are shown as data.
pub(crate) fn plain(text: &str, max: usize) -> String {
    let mut out: String = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(max)
        .collect();
    if text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .nth(max)
        .is_some()
    {
        out.push('\u{2026}');
    }
    out
}

/// A state's icon, each a different shape so state never relies on colour
/// alone.
pub(crate) fn state_icon(state: TaskState) -> &'static str {
    match state {
        TaskState::Done => "icons/check.svg",
        TaskState::Running => "icons/status-solid-working.svg",
        TaskState::Starting | TaskState::Queued => "icons/status-outline-idle.svg",
        TaskState::AwaitingApproval => "icons/bell.svg",
        TaskState::Failed | TaskState::FinishedUnreported => "icons/status-outline-blocked.svg",
        TaskState::Cancelled | TaskState::Denied => "icons/close.svg",
    }
}

/// Which tasks of a tree the Tasks tab lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Filter {
    #[default]
    All,
    /// Tasks still open, with their ancestors.
    Open,
    /// Failed tasks and those that ended without a report, with their
    /// ancestors.
    Failed,
}

impl Filter {
    pub(crate) const ALL: &[Filter] = &[Filter::All, Filter::Open, Filter::Failed];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Filter::All => trk("All"),
            Filter::Open => trk("Open"),
            Filter::Failed => trk("Failed"),
        }
    }

    fn matches(self, state: TaskState) -> bool {
        match self {
            Filter::All => true,
            Filter::Open => !state.is_terminal(),
            Filter::Failed => matches!(state, TaskState::Failed | TaskState::FinishedUnreported),
        }
    }
}

/// The ids of `tasks` that `filter` keeps: the matching tasks and every
/// ancestor of one, so a kept task never shows without its path to the root.
pub(crate) fn kept(tasks: &[Task], filter: Filter) -> HashSet<i64> {
    let parent: HashMap<i64, Option<i64>> =
        tasks.iter().map(|task| (task.id, task.parent_id)).collect();
    let mut kept = HashSet::new();
    for task in tasks.iter().filter(|task| filter.matches(task.state)) {
        let mut next = Some(task.id);
        // `insert` is false once an id is kept, which also ends a cycle.
        while let Some(id) = next.filter(|id| kept.insert(*id)) {
            next = parent.get(&id).copied().flatten();
        }
    }
    kept
}

/// The order the root strip shows `trees` in, as indices: open roots first,
/// then ended ones, each newest first. The first is the default pick.
pub(crate) fn strip(trees: &[Tree]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..trees.len()).collect();
    let key = |index: &usize| {
        let root = trees[*index]
            .tasks
            .iter()
            .find(|task| task.parent_id.is_none());
        (
            root.is_none_or(|root| root.state.is_terminal()),
            std::cmp::Reverse(root.map_or(i64::MIN, |root| root.id)),
        )
    };
    order.sort_by_key(key);
    order
}
