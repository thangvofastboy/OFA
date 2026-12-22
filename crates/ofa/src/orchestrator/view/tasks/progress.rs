//! What a tree's progress header draws: the stacked state bar, the limit
//! gauges, each row's time bar and the summary line. Pure, so it is
//! table-tested without a window.

use super::tree::Tree;
use crate::ledger::{Task, TaskState};
use crate::tasks::TreeUsage;
use chrono::{DateTime, Utc};

/// The order the stacked bar and its legend show states in.
pub(crate) const ORDER: &[TaskState] = &[
    TaskState::Done,
    TaskState::Running,
    TaskState::Starting,
    TaskState::AwaitingApproval,
    TaskState::Queued,
    TaskState::Failed,
    TaskState::FinishedUnreported,
    TaskState::Cancelled,
    TaskState::Denied,
];

/// Which limit a gauge measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GaugeKind {
    Running,
    Total,
    Depth,
    /// Spend in millionths of a US dollar.
    Budget,
}

/// One gauge: how much of a limit the tree uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gauge {
    /// The value reached the limit.
    pub(crate) full: bool,
    pub(crate) kind: GaugeKind,
    /// `None` when the tree has no such limit: the value is shown alone.
    pub(crate) limit: Option<u64>,
    pub(crate) value: u64,
}

/// The summary card's line: "1/7 done · 2 running · 1 failed · 2/3 slots".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) done: u32,
    /// Failed or ended without a report.
    pub(crate) failed: u32,
    /// The root's `max_running`, when its limits are known.
    pub(crate) max_running: Option<u32>,
    /// Starting or running.
    pub(crate) running: u32,
    /// Running slots in use, as placement counts them.
    pub(crate) slots: u32,
    /// Sub-tasks; the root is not counted.
    pub(crate) total: u32,
}

/// The tree's sub-tasks, the root left out.
fn subtasks(tree: &Tree) -> impl Iterator<Item = &Task> {
    tree.tasks.iter().filter(|task| task.parent_id.is_some())
}

/// Sub-task counts by state in the bar's order, zero counts left out.
pub(crate) fn segments(tree: &Tree) -> Vec<(TaskState, u32)> {
    ORDER
        .iter()
        .map(|state| {
            let count = subtasks(tree).filter(|task| task.state == *state).count();
            (*state, u32::try_from(count).unwrap_or(u32::MAX))
        })
        .filter(|(_, count)| *count > 0)
        .collect()
}

/// The running, total, depth and budget gauges, in that order.
pub(crate) fn gauges(tree: &Tree, usage: &TreeUsage) -> Vec<Gauge> {
    let limits = tree.limits.as_ref();
    let depth = tree.tasks.iter().map(|task| task.depth).max().unwrap_or(0);
    let gauge = |kind, value: u64, limit: Option<u64>| Gauge {
        full: limit.is_some_and(|limit| value >= limit),
        kind,
        limit,
        value,
    };
    vec![
        gauge(
            GaugeKind::Running,
            usage.running.into(),
            limits.map(|limits| limits.max_running.into()),
        ),
        gauge(
            GaugeKind::Total,
            usage.total.into(),
            limits.map(|limits| limits.max_total.into()),
        ),
        gauge(
            GaugeKind::Depth,
            depth.into(),
            limits.map(|limits| limits.max_depth.into()),
        ),
        gauge(
            GaugeKind::Budget,
            u64::try_from(usage.spend_micro_usd).unwrap_or(0),
            limits
                .and_then(|limits| limits.budget_micro_usd)
                .map(|budget| u64::try_from(budget).unwrap_or(0)),
        ),
    ]
}

/// The time the tree's rows share: from the root's creation to its last
/// change once it ended, else to `now`.
pub(crate) fn span(root: &Task, now: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    let end = if root.state.is_terminal() {
        root.updated_at
    } else {
        now
    };
    (root.created_at, end)
}

/// `task`'s bar as its left edge and width, both shares of `span` clamped
/// to 0..1; `None` when it never started. The renderer widens a bar under
/// 2 px to 2 px so a short task still shows.
pub(crate) fn time_bar(
    task: &Task,
    span: (DateTime<Utc>, DateTime<Utc>),
    now: DateTime<Utc>,
) -> Option<(f32, f32)> {
    let start = task.started_at?;
    let end = if task.state.is_terminal() {
        task.updated_at
    } else {
        now
    };
    let length = (span.1 - span.0).num_milliseconds();
    if length <= 0 {
        return Some((0., 0.));
    }
    let share =
        |at: DateTime<Utc>| ((at - span.0).num_milliseconds() as f64 / length as f64).clamp(0., 1.);
    let left = share(start);
    Some((left as f32, (share(end) - left).max(0.) as f32))
}

/// The summary card's counts.
pub(crate) fn summary(tree: &Tree, usage: &TreeUsage) -> Summary {
    let mut summary = Summary {
        max_running: tree.limits.as_ref().map(|limits| limits.max_running),
        slots: usage.running,
        ..Summary::default()
    };
    for task in subtasks(tree) {
        summary.total += 1;
        match task.state {
            TaskState::Done => summary.done += 1,
            TaskState::Starting | TaskState::Running => summary.running += 1,
            TaskState::Failed | TaskState::FinishedUnreported => summary.failed += 1,
            _ => {}
        }
    }
    summary
}
