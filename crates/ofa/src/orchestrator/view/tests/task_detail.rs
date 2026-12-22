//! The Tasks tab's task detail, headless: the buttons the action matrix
//! offers, the message field, Review and Re-run, and how an approval or a
//! re-run is told. Trees are handed to the view directly; nothing reaches
//! `herdr`, the app's ledger or a real config.
#![allow(clippy::expect_used)]
use super::task_actions::{show, shows, two_trees, wide};
use crate::ledger::{Reason, TaskState};
use crate::orchestrator::view::{Event, LiveAgent, OrchestratorView, tasks::placed};
use crate::tasks::Spawned;
use crate::teleport::AgentKind;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use herdr_client::protocol::AgentStatus;
use std::{cell::RefCell, rc::Rc, sync::Arc};

fn spawned(id: i64, state: TaskState, reason: Option<Reason>) -> Spawned {
    Spawned {
        after: None,
        branch: None,
        id,
        pane: None,
        profile: None,
        reason,
        state,
        warning: None,
    }
}

/// The agent Herdr shows in pane `pane` of this machine's default session.
fn agent(pane: &str, status: AgentStatus) -> LiveAgent {
    LiveAgent {
        endpoint: 0,
        host: None,
        session: None,
        workspace_id: "w1".into(),
        pane_id: pane.into(),
        status,
        title: None,
    }
}

fn pick(view: &Entity<OrchestratorView>, cx: &mut VisualTestContext, root: i64, id: i64) {
    view.update(cx, |view, cx| {
        // Root retries open the start dialog, whose read must stay off the
        // app's config.
        view.tasks.config = Some(crate::config::Tasks::default());
        view.tasks.root = Some(root);
        view.tasks.selected = Some(id);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn an_approval_or_re_run_in_a_paused_tree_says_it_is_queued_not_started() {
    let paused = placed(&spawned(7, TaskState::Queued, Some(Reason::Paused)), None);
    assert!(paused.contains("paused"), "{paused}");
    assert!(!paused.contains("starting"), "{paused}");
    let waits = placed(&spawned(7, TaskState::Queued, None), None);
    assert!(waits.contains("task it waits on"), "{waits}");
    let started = placed(&spawned(7, TaskState::Starting, None), None);
    assert!(started.contains("starting"), "{started}");
    let rerun = placed(
        &spawned(9, TaskState::Queued, Some(Reason::Paused)),
        Some(3),
    );
    assert!(rerun.contains("re-runs task 3"), "{rerun}");
    assert!(rerun.contains("paused"), "{rerun}");
    let over = placed(
        &spawned(9, TaskState::AwaitingApproval, Some(Reason::MaxRunning)),
        Some(3),
    );
    assert!(over.contains("approval"), "{over}");
}

#[gpui::test]
fn the_message_field_shows_only_for_a_running_task_with_its_own_live_agent(
    cx: &mut TestAppContext,
) {
    let (view, cx) = wide(cx);
    let mut trees = two_trees();
    trees[0].tasks[1].pane = Some("p6".into());
    trees[0].tasks[3].pane = Some("p8".into());
    show(&view, cx, trees);
    pick(&view, cx, 5, 6);
    assert!(shows(cx, "task-detail".into()));
    assert!(!shows(cx, "task-message".into()), "no live agent");
    view.update(cx, |view, cx| {
        view.live = Arc::new(vec![
            agent("p6", AgentStatus::Working),
            agent("p8", AgentStatus::Idle),
        ]);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(shows(cx, "task-message".into()));
    assert!(shows(cx, "task-send-6".into()));
    assert!(shows(cx, "task-act-open-6".into()), "Open pane leads");
    assert!(shows(cx, "task-cancel-6".into()));
    // A done task's agent may still be live; it takes no message.
    pick(&view, cx, 5, 8);
    assert!(!shows(cx, "task-message".into()));
    assert!(shows(cx, "task-act-open-8".into()));
    assert!(
        !shows(cx, "task-cancel-8".into()),
        "a done task has no cancel"
    );
}

#[gpui::test]
fn an_empty_message_sends_nothing(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    let mut trees = two_trees();
    trees[0].tasks[1].pane = Some("p6".into());
    show(&view, cx, trees);
    view.update(cx, |view, cx| {
        view.act_on_task(6, crate::orchestrator::view::tasks::Act::Message, cx);
        assert!(view.tasks.busy.is_empty(), "nothing went out");
        assert!(view.tasks.outcome.is_none());
    });
}

#[gpui::test]
fn review_opens_the_task_worktree_against_its_start(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    let events: Rc<RefCell<Vec<Event>>> = Rc::default();
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &Event, _| {
            seen.borrow_mut().push(event.clone())
        })
        .detach();
    });
    let mut trees = two_trees();
    let done = &mut trees[0].tasks[3];
    done.worktree = Some("/work/repo-t8".into());
    done.base = Some("1a2b3c4".into());
    done.workspace = Some("w8".into());
    // The same task on an SSH host has no review here.
    let far = &mut trees[1].tasks[1];
    far.worktree = Some("/work/repo-t2".into());
    far.host = Some("box".into());
    show(&view, cx, trees);
    pick(&view, cx, 1, 2);
    assert!(
        !shows(cx, "task-act-review-2".into()),
        "not on this machine"
    );
    pick(&view, cx, 5, 8);
    let review = cx
        .debug_bounds("task-act-review-8")
        .expect("a local worktree's review");
    cx.simulate_click(review.center(), Modifiers::none());
    cx.run_until_parked();
    let events = events.borrow();
    let Some(Event::OpenTaskReview(review)) = events.last() else {
        panic!("no review asked for: {events:?}");
    };
    assert_eq!(review.checkout.repo_key, "/repo/.git");
    assert_eq!(review.checkout.branch, "ofa/t8");
    assert_eq!(review.checkout.checkout.as_deref(), Some("/work/repo-t8"));
    assert_eq!(review.base.as_deref(), Some("1a2b3c4"));
    assert_eq!(review.workspace.as_deref(), Some("w8"));
    assert_eq!(review.agent, None, "no live agent takes the notes");
}

#[gpui::test]
fn a_failed_sub_task_offers_re_run_until_it_has_one(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    show(&view, cx, two_trees());
    pick(&view, cx, 1, 2);
    assert!(shows(cx, "task-act-retry-2".into()));
    view.update(cx, |view, cx| {
        view.tasks.retried.insert(2);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!shows(cx, "task-act-retry-2".into()), "re-run already");
}

#[gpui::test]
fn re_running_a_root_opens_the_start_dialog_with_its_goal_and_limits(cx: &mut TestAppContext) {
    let (view, cx) = wide(cx);
    let mut trees = two_trees();
    trees[1].tasks[0].state = TaskState::Failed;
    trees[1].tasks[0].kind = "codex".into();
    // The tree's own limits, not `[tasks]`'s, fill the dialog.
    if let Some(limits) = &mut trees[1].limits {
        limits.max_running = 4;
    }
    show(&view, cx, trees);
    pick(&view, cx, 1, 1);
    let retry = cx
        .debug_bounds("task-act-retry-1")
        .expect("a failed root's re-run");
    cx.simulate_click(retry.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert!(view.tasks.busy.is_empty(), "nothing started");
        let dialog = view.tasks.start.as_ref().expect("the start dialog");
        assert_eq!(dialog.kind, AgentKind::Codex);
        assert_eq!(dialog.goal.read(cx).text(), "Do step 1");
        let limits = dialog.limits.as_ref().expect("the tree's limits");
        assert_eq!(limits.max_running, 4);
        assert_eq!(limits.budget_micro_usd, Some(5_000_000));
    });
}
