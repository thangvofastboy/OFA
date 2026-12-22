//! The Tasks tab's wide layout, headless: the root strip, the shown tree's
//! progress header and tree actions, the filter and the row actions. Trees
//! are handed to the view directly; nothing reaches `herdr`, the app's
//! ledger or a real config.
#![allow(clippy::expect_used)]
use super::tasks::task;
use crate::ledger::{Limits, Task, TaskState};
use crate::orchestrator::{
    Request, Timing,
    view::{
        LiveAgent, Look, OrchestratorView,
        tasks::{Loaded, tree},
    },
};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use herdr_client::{ConnectTarget, protocol::AgentStatus};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

pub(super) fn wide(cx: &mut TestAppContext) -> (Entity<OrchestratorView>, &mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let request = Request {
        target: ConnectTarget::Local,
        checkout: dir.path().to_string_lossy().into_owned(),
        workspace_id: "w1".into(),
        token: None,
        data_root: Some(dir.path().join("data")),
        tracker_rules: Vec::new(),
        timing: Timing::default(),
    };
    let config = crate::config::Config::default();
    let look = Look {
        theme: crate::config::Theme::default(),
        ui: config.ui.clone(),
        mono: config.terminal.clone(),
    };
    // claude-swap's home is an empty directory, so no real profile is read.
    let home = dir.path().join("home");
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = OrchestratorView::tasks_only(request, look, cx);
        view.tasks.home = Some(home);
        view
    });
    cx.simulate_resize(size(px(1400.), px(1000.)));
    (view, cx)
}

pub(super) fn limits() -> Limits {
    Limits {
        max_running: 2,
        max_total: 12,
        max_depth: 2,
        allowed_kinds: vec!["claude".into()],
        allowed_profiles: Vec::new(),
        budget_micro_usd: Some(5_000_000),
    }
}

/// `tasks` with every one moved under root `root`.
fn rooted(root: i64, tasks: Vec<Task>) -> tree::Tree {
    tree::Tree {
        limits: Some(limits()),
        tasks: tasks
            .into_iter()
            .map(|mut task| {
                task.root_id = root;
                task
            })
            .collect(),
    }
}

/// Hands `trees` to the view as a finished read.
pub(super) fn show(
    view: &Entity<OrchestratorView>,
    cx: &mut VisualTestContext,
    trees: Vec<tree::Tree>,
) {
    view.update(cx, |view, cx| {
        let asked = view.tasks_ask(cx);
        let loaded = Loaded {
            defaults: Some(limits()),
            profiles: Vec::new(),
            roles: BTreeMap::new(),
            trees,
        };
        assert!(view.tasks_answer(asked, Ok(loaded), cx));
    });
    cx.run_until_parked();
}

pub(super) fn shows(cx: &mut VisualTestContext, selector: String) -> bool {
    // `debug_bounds` takes a `&'static str`.
    cx.debug_bounds(selector.leak()).is_some()
}

/// An ended root 1 with a failed child, and an open root 5 with a running
/// child, a child awaiting approval and a done grandchild under it.
pub(super) fn two_trees() -> Vec<tree::Tree> {
    vec![
        rooted(
            5,
            vec![
                task(5, None, TaskState::Running),
                task(6, Some(5), TaskState::Running),
                task(7, Some(5), TaskState::AwaitingApproval),
                task(8, Some(6), TaskState::Done),
            ],
        ),
        rooted(
            1,
            vec![
                task(1, None, TaskState::Done),
                task(2, Some(1), TaskState::Failed),
            ],
        ),
    ]
}

#[test]
fn every_state_has_an_icon_and_shapes_tell_open_failed_and_ended_apart() {
    for &state in TaskState::ALL {
        assert!(tree::state_icon(state).starts_with("icons/"), "{state}");
    }
    let shapes: HashSet<&str> = [
        TaskState::Done,
        TaskState::Running,
        TaskState::Queued,
        TaskState::AwaitingApproval,
        TaskState::Failed,
        TaskState::Cancelled,
    ]
    .into_iter()
    .map(tree::state_icon)
    .collect();
    assert_eq!(shapes.len(), 6, "each group has its own shape");
}

#[test]
fn the_filter_keeps_matching_tasks_and_their_ancestors() {
    let tasks = vec![
        task(1, None, TaskState::Running),
        task(2, Some(1), TaskState::Done),
        task(3, Some(2), TaskState::Failed),
        task(4, Some(1), TaskState::Queued),
        task(5, Some(1), TaskState::FinishedUnreported),
    ];
    let kept = |filter| {
        let mut ids: Vec<i64> = tree::kept(&tasks, filter).into_iter().collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(kept(tree::Filter::All), [1, 2, 3, 4, 5]);
    assert_eq!(kept(tree::Filter::Open), [1, 4]);
    // The done #2 stays as the path from the root to the failed #3.
    assert_eq!(kept(tree::Filter::Failed), [1, 2, 3, 5]);
}

#[test]
fn the_strip_lists_open_roots_first_each_newest_first() {
    let trees = vec![
        rooted(9, vec![task(9, None, TaskState::Done)]),
        rooted(7, vec![task(7, None, TaskState::Running)]),
        rooted(4, vec![task(4, None, TaskState::Cancelled)]),
        rooted(3, vec![task(3, None, TaskState::Queued)]),
    ];
    let ids: Vec<i64> = tree::strip(&trees)
        .into_iter()
        .map(|index| trees[index].tasks[0].id)
        .collect();
    assert_eq!(ids, [7, 3, 9, 4]);
}

#[gpui::test]
fn the_strip_shows_every_root_and_the_open_one_is_shown_first(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    show(&view, cx, two_trees());
    assert!(shows(cx, "tasks-strip".into()));
    assert!(shows(cx, "task-root-5".into()));
    assert!(shows(cx, "task-root-1".into()));
    // Root 5 has a task awaiting approval; root 1 has none.
    assert!(shows(cx, "task-root-waiting-5".into()));
    assert!(!shows(cx, "task-root-waiting-1".into()));
    // The open root is picked by default: its header, gauges and rows.
    assert!(shows(cx, "tasks-progress".into()));
    for index in 0..4 {
        assert!(shows(cx, format!("task-gauge-{index}")), "gauge {index}");
    }
    assert!(shows(cx, "task-row-6".into()));
    assert!(!shows(cx, "task-row-2".into()), "another root's row");
    assert!(shows(cx, "task-detail-empty".into()));
    // The approval card is pinned whichever root is shown.
    assert!(shows(cx, "task-approval-7".into()));
    let chip = cx.debug_bounds("task-root-1").expect("root 1's chip");
    cx.simulate_click(chip.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, _| assert_eq!(view.tasks.root, Some(1)));
    assert!(shows(cx, "task-row-2".into()));
    assert!(!shows(cx, "task-row-6".into()));
    assert!(shows(cx, "task-approval-7".into()));
}

#[gpui::test]
fn an_open_tree_offers_pause_and_cancel_and_a_paused_one_resume(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    show(&view, cx, two_trees());
    assert!(shows(cx, "task-pause-5".into()));
    assert!(!shows(cx, "task-resume-5".into()));
    let cancel = cx
        .debug_bounds("task-tree-cancel-5")
        .expect("an open tree's cancel");
    cx.simulate_click(cancel.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert_eq!(view.tasks.confirm_cancel, Some(5), "cancel asks first");
        assert!(view.tasks.busy.is_empty());
    });
    view.update(cx, |view, cx| {
        view.tasks.confirm_cancel = None;
        view.tasks.paused.insert(5);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(shows(cx, "task-resume-5".into()));
    assert!(!shows(cx, "task-pause-5".into()));
    // An ended tree has neither.
    view.update(cx, |view, cx| {
        view.tasks.root = Some(1);
        cx.notify();
    });
    cx.run_until_parked();
    for name in ["pause", "resume", "tree-cancel"] {
        assert!(!shows(cx, format!("task-{name}-1")), "{name}");
    }
}

#[gpui::test]
fn the_failed_filter_keeps_only_failed_rows_and_their_path(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    let mut trees = two_trees();
    trees[0].tasks.push(task(9, Some(6), TaskState::Failed));
    trees[0].tasks[4].root_id = 5;
    show(&view, cx, trees);
    assert!(shows(cx, "task-row-8".into()));
    // "All", "Open", "Failed" in that order.
    let failed = cx.debug_bounds("tasks-filter-2").expect("the Failed chip");
    cx.simulate_click(failed.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert_eq!(view.tasks.filter, tree::Filter::Failed)
    });
    for id in [5, 6, 9] {
        assert!(shows(cx, format!("task-row-{id}")), "#{id} is kept");
    }
    for id in [7, 8] {
        assert!(!shows(cx, format!("task-row-{id}")), "#{id} is hidden");
    }
}

#[gpui::test]
fn a_selected_row_with_a_live_agent_offers_open_pane(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    let mut trees = two_trees();
    trees[0].tasks[1].pane = Some("p6".into());
    show(&view, cx, trees);
    assert!(!shows(cx, "task-hover-open-6".into()), "no live agent yet");
    view.update(cx, |view, cx| {
        view.live = Arc::new(vec![LiveAgent {
            endpoint: 0,
            host: None,
            session: None,
            workspace_id: "w1".into(),
            pane_id: "p6".into(),
            status: AgentStatus::Working,
            title: None,
        }]);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        !shows(cx, "task-hover-open-6".into()),
        "only on hover or pick"
    );
    let row = cx.debug_bounds("task-row-6").expect("#6's row");
    cx.simulate_click(row.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, _| assert_eq!(view.tasks.selected, Some(6)));
    assert!(shows(cx, "task-detail".into()));
    assert!(shows(cx, "task-hover-open-6".into()));
}
