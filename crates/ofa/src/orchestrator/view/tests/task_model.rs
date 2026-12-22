//! The Tasks tab's pure models: the action matrix by state and the progress
//! header's bar, gauges, time bars and summary. No window.
use super::tasks::task;
use crate::ledger::{Limits, Task, TaskState};
use crate::orchestrator::view::tasks::{
    actions::{Facts, TaskAction, TreeAction, task_actions, tree_actions},
    progress::{self, Gauge, GaugeKind, Summary},
    tree::Tree,
};
use crate::tasks::TreeUsage;
use chrono::{DateTime, Duration, TimeZone, Utc};

fn at(minutes: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 21, 10, 0, 0)
        .single()
        .unwrap_or_default()
        + Duration::minutes(minutes)
}

fn sub(id: i64, state: TaskState) -> Task {
    task(id, Some(1), state)
}

/// Every fact on, so each row of the matrix shows its widest offer.
const ALL_FACTS: Facts = Facts {
    agent_live: true,
    has_pane: true,
    local: true,
    retried: false,
};

#[test]
fn matrix_offers_by_state() {
    use TaskAction::*;
    use TaskState::*;
    let cases: &[(TaskState, &[TaskAction])] = &[
        (Queued, &[Cancel]),
        (AwaitingApproval, &[Approve, Deny, Cancel]),
        (Starting, &[OpenPane, Cancel]),
        (Running, &[OpenPane, Review, Message, Cancel]),
        (Done, &[OpenPane, Review]),
        (Failed, &[OpenPane, Review, Retry]),
        (FinishedUnreported, &[OpenPane, Review, Retry]),
        (Cancelled, &[Review, Retry]),
        (Denied, &[Review]),
    ];
    for state in TaskState::ALL {
        assert!(
            cases.iter().any(|(case, _)| case == state),
            "{state} has no row"
        );
    }
    for (state, want) in cases {
        let mut task = sub(2, *state);
        task.worktree = Some("/w/t2".into());
        assert_eq!(task_actions(&task, &ALL_FACTS), *want, "{state}");
    }
}

#[test]
fn matrix_follows_the_facts() {
    let mut running = sub(2, TaskState::Running);
    running.worktree = Some("/w/t2".into());
    let none = Facts::default();
    // No pane, remote, no live agent: only Cancel is left.
    assert_eq!(task_actions(&running, &none), [TaskAction::Cancel]);
    // A worktree on another machine is not reviewed here.
    let remote = Facts {
        local: false,
        ..ALL_FACTS
    };
    assert!(!task_actions(&running, &remote).contains(&TaskAction::Review));
    // No worktree, nothing to review.
    running.worktree = None;
    assert!(!task_actions(&running, &ALL_FACTS).contains(&TaskAction::Review));
    // A message needs the task's own live agent, and only while running.
    let gone = Facts {
        agent_live: false,
        ..ALL_FACTS
    };
    assert!(!task_actions(&running, &gone).contains(&TaskAction::Message));
    let starting = sub(2, TaskState::Starting);
    assert!(!task_actions(&starting, &ALL_FACTS).contains(&TaskAction::Message));
}

#[test]
fn rerun_once_for_a_subtask_always_for_a_root() {
    let retried = Facts {
        retried: true,
        ..ALL_FACTS
    };
    for state in [
        TaskState::Failed,
        TaskState::FinishedUnreported,
        TaskState::Cancelled,
    ] {
        assert!(!task_actions(&sub(2, state), &retried).contains(&TaskAction::Retry));
        // A root's re-run opens the start dialog, never a linked re-run.
        assert!(task_actions(&task(1, None, state), &retried).contains(&TaskAction::Retry));
    }
    assert!(!task_actions(&sub(2, TaskState::Denied), &ALL_FACTS).contains(&TaskAction::Retry));
}

#[test]
fn tree_actions_while_open_and_after() {
    let open = task(1, None, TaskState::Running);
    assert_eq!(
        tree_actions(&open, false, 0),
        [
            TreeAction::EditLimits,
            TreeAction::Pause,
            TreeAction::Tidy(0),
            TreeAction::CancelTree,
        ]
    );
    assert_eq!(
        tree_actions(&open, true, 2),
        [
            TreeAction::EditLimits,
            TreeAction::Resume,
            TreeAction::Tidy(2),
            TreeAction::CancelTree
        ]
    );
    let done = task(1, None, TaskState::Done);
    assert_eq!(tree_actions(&done, false, 3), [TreeAction::Tidy(3)]);
    assert_eq!(tree_actions(&done, false, 0), [TreeAction::Tidy(0)]);
}

fn tree(tasks: Vec<Task>, limits: Option<Limits>) -> Tree {
    Tree { limits, tasks }
}

fn limits(budget: Option<i64>) -> Limits {
    Limits {
        max_running: 3,
        max_total: 7,
        max_depth: 2,
        allowed_kinds: Vec::new(),
        allowed_profiles: Vec::new(),
        budget_micro_usd: budget,
    }
}

fn mockup() -> Tree {
    tree(
        vec![
            task(1, None, TaskState::Running),
            sub(2, TaskState::Done),
            sub(3, TaskState::Running),
            sub(4, TaskState::Starting),
            sub(5, TaskState::Queued),
            sub(6, TaskState::Failed),
            sub(7, TaskState::AwaitingApproval),
            sub(8, TaskState::Queued),
        ],
        Some(limits(None)),
    )
}

#[test]
fn segments_count_subtasks_in_order() {
    assert_eq!(
        progress::segments(&mockup()),
        [
            (TaskState::Done, 1),
            (TaskState::Running, 1),
            (TaskState::Starting, 1),
            (TaskState::AwaitingApproval, 1),
            (TaskState::Queued, 2),
            (TaskState::Failed, 1),
        ]
    );
    assert!(progress::segments(&tree(vec![task(1, None, TaskState::Done)], None)).is_empty());
    for state in TaskState::ALL {
        assert!(progress::ORDER.contains(state), "{state} not in the bar");
    }
}

#[test]
fn gauges_fill_at_their_limits() {
    let mut deep = mockup();
    deep.tasks[2].depth = 2;
    let usage = TreeUsage {
        running: 3,
        total: 6,
        spend_micro_usd: 1_500_000,
    };
    let gauge = |kind, value, limit: Option<u64>, full| Gauge {
        full,
        kind,
        limit,
        value,
    };
    assert_eq!(
        progress::gauges(&deep, &usage),
        [
            gauge(GaugeKind::Running, 3, Some(3), true),
            gauge(GaugeKind::Total, 6, Some(7), false),
            gauge(GaugeKind::Depth, 2, Some(2), true),
            gauge(GaugeKind::Budget, 1_500_000, None, false),
        ]
    );
    deep.limits = Some(limits(Some(1_000_000)));
    let budget = progress::gauges(&deep, &usage)
        .into_iter()
        .find(|gauge| gauge.kind == GaugeKind::Budget);
    assert_eq!(
        budget,
        Some(gauge(GaugeKind::Budget, 1_500_000, Some(1_000_000), true))
    );
    // No limits: values alone, never full.
    deep.limits = None;
    assert!(
        progress::gauges(&deep, &usage)
            .iter()
            .all(|gauge| gauge.limit.is_none() && !gauge.full)
    );
}

#[test]
fn time_bars_share_the_tree_span() {
    let mut root = task(1, None, TaskState::Running);
    root.created_at = at(0);
    let now = at(100);
    let span = progress::span(&root, now);
    assert_eq!(span, (at(0), now));

    let mut done = sub(2, TaskState::Done);
    done.started_at = Some(at(10));
    done.updated_at = at(30);
    assert_eq!(progress::time_bar(&done, span, now), Some((0.1, 0.2)));

    // An open task runs to now.
    let mut running = sub(3, TaskState::Running);
    running.started_at = Some(at(50));
    assert_eq!(progress::time_bar(&running, span, now), Some((0.5, 0.5)));

    // Never started: no bar.
    let mut queued = sub(4, TaskState::Queued);
    queued.started_at = None;
    assert_eq!(progress::time_bar(&queued, span, now), None);

    // Outside the span: clamped.
    let mut early = sub(5, TaskState::Done);
    early.started_at = Some(at(-20));
    early.updated_at = at(200);
    assert_eq!(progress::time_bar(&early, span, now), Some((0., 1.)));

    // An ended root's span stops at its last change.
    root.state = TaskState::Done;
    root.updated_at = at(40);
    assert_eq!(progress::span(&root, now), (at(0), at(40)));
    // An empty span draws nothing wide, rather than dividing by zero.
    assert_eq!(
        progress::time_bar(&done, (at(5), at(5)), now),
        Some((0., 0.))
    );
}

#[test]
fn summary_counts_the_card_line() {
    let usage = TreeUsage {
        running: 2,
        total: 6,
        spend_micro_usd: 0,
    };
    let mut tree = mockup();
    tree.tasks.push(sub(9, TaskState::FinishedUnreported));
    assert_eq!(
        progress::summary(&tree, &usage),
        Summary {
            done: 1,
            failed: 2,
            max_running: Some(3),
            running: 2,
            slots: 2,
            total: 8,
        }
    );
}
