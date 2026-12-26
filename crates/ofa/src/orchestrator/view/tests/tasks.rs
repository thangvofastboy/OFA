//! The Tasks tab and its start dialog, headless: trees come from a ledger
//! in a temporary directory or are handed to the view directly; nothing
//! reaches `herdr`, the app's ledger or a real config.
#![allow(clippy::expect_used)]
use crate::ledger::{Limits, NewTask, Reason, Store, Task, TaskState};
use crate::orchestrator::{
    Request, Timing,
    view::{
        Look, OrchestratorView, TaskStartPrefill,
        rows::Tab,
        tasks::{Loaded, tree},
    },
};
use crate::teleport::AgentKind;
use chrono::{TimeZone, Utc};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use herdr_client::ConnectTarget;
use std::{cell::RefCell, collections::BTreeMap, ffi::OsString, rc::Rc};

pub(super) fn view(cx: &mut TestAppContext) -> (Entity<OrchestratorView>, &mut VisualTestContext) {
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
    cx.add_window_view(|_, cx| {
        let mut view = OrchestratorView::new(request, look, cx);
        view.tasks.home = Some(home);
        view
    })
}

fn limits() -> Limits {
    Limits {
        max_running: 3,
        max_total: 12,
        max_depth: 2,
        allowed_kinds: vec!["claude".into()],
        allowed_profiles: Vec::new(),
        budget_micro_usd: None,
    }
}

pub(super) fn task(id: i64, parent: Option<i64>, state: TaskState) -> Task {
    let at = Utc.with_ymd_and_hms(2026, 12, 21, 10, 0, 0).unwrap();
    Task {
        id,
        root_id: 1,
        parent_id: parent,
        repo: "/repo/.git".into(),
        title: format!("Task {id}"),
        prompt: format!("Do step {id}"),
        role: parent.map(|_| "code".into()),
        kind: "claude".into(),
        model: Some("sonnet".into()),
        effort: None,
        profile: None,
        launch_profile: None,
        state,
        after_id: None,
        retry_of: None,
        host: None,
        session: None,
        workspace: None,
        pane: None,
        terminal: None,
        agent_name: None,
        worktree: None,
        branch: Some(format!("ofa/t{id}")),
        base: None,
        report: None,
        report_status: None,
        reason: None,
        notice_delivered: false,
        depth: u32::from(parent.is_some()),
        created_at: at,
        started_at: Some(at),
        updated_at: at,
    }
}

fn loaded(tasks: Vec<Task>) -> Loaded {
    Loaded {
        defaults: Some(limits()),
        profiles: Vec::new(),
        roles: BTreeMap::from([("code".into(), "claude:sonnet".into())]),
        trees: vec![tree::Tree {
            limits: Some(limits()),
            tasks,
        }],
    }
}

/// Hands `tasks` to the view as a finished read, on the Tasks tab.
pub(super) fn show(view: &Entity<OrchestratorView>, cx: &mut VisualTestContext, tasks: Vec<Task>) {
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.tab = Tab::Tasks;
            let asked = view.tasks_ask(cx);
            assert!(view.tasks_answer(asked, Ok(loaded(tasks)), cx));
        })
    });
    cx.run_until_parked();
}

#[test]
fn the_tree_lists_children_under_their_parent_oldest_first() {
    let mut orphan = task(9, Some(42), TaskState::Queued);
    orphan.root_id = 1;
    let trees = [tree::Tree {
        limits: None,
        tasks: vec![
            task(1, None, TaskState::Running),
            task(2, Some(1), TaskState::Done),
            task(3, Some(1), TaskState::Running),
            task(4, Some(2), TaskState::Failed),
            orphan,
        ],
    }];
    let rows: Vec<(i64, usize)> = tree::rows(&trees)
        .iter()
        .map(|row| (trees[0].tasks[row.index].id, row.depth))
        .collect();
    // The orphan, whose parent is not in the tree, sits under the root.
    assert_eq!(rows, [(1, 0), (2, 1), (4, 2), (3, 1), (9, 1)]);
}

#[test]
fn every_state_and_reason_has_words() {
    for &state in TaskState::ALL {
        assert!(!tree::state_label(state).is_empty(), "{state}");
    }
    for &reason in Reason::ALL {
        assert!(!tree::reason_label(reason).is_empty(), "{reason}");
    }
}

#[test]
fn agent_text_is_drawn_plain_and_bounded() {
    assert_eq!(tree::plain("a\u{1b}[31mb\nc", 100), "a[31mb\nc");
    assert_eq!(tree::plain("abcdef", 3), "abc\u{2026}");
    assert_eq!(tree::plain("abc", 3), "abc");
}

#[gpui::test]
fn a_read_of_the_ledger_runs_in_the_background(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let new = |title: &str, kind: &str| NewTask {
        repo: "/repo/.git".into(),
        title: title.into(),
        prompt: title.into(),
        role: None,
        kind: kind.into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    };
    let root = store
        .insert_root(&new("Ship it", "claude"), &limits(), None, Utc::now())
        .unwrap();
    store
        .transition(
            root,
            &[TaskState::Starting],
            TaskState::Running,
            crate::ledger::ReasonChange::Keep,
            Utc::now(),
        )
        .unwrap();
    let child = store
        .insert_child(root, &new("Design", "gemini"), None, Utc::now())
        .unwrap();
    assert_eq!(child.state, TaskState::AwaitingApproval);
    drop(store);
    let (view, cx) = view(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.tasks.config = Some(crate::config::Tasks::default());
            view.tasks.ledger = Some(path.clone());
            view.tab = Tab::Tasks;
            view.read_tasks(cx);
        })
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert!(!view.tasks.loading);
        assert_eq!(view.tasks.read_error, None);
        assert_eq!(view.tasks_count(), 2);
    });
    // The child waits over a limit: its approval card shows both answers.
    // `debug_bounds` takes a `&'static str`.
    for name in ["approval", "approve", "deny"] {
        let selector: &'static str = format!("task-{name}-{}", child.id).leak();
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
}

#[gpui::test]
fn an_older_read_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        let first = view.tasks_ask(cx);
        let second = view.tasks_ask(cx);
        let fresh = loaded(vec![task(1, None, TaskState::Running)]);
        assert!(view.tasks_answer(second, Ok(fresh), cx));
        assert!(!view.tasks_answer(first, Ok(Loaded::default()), cx));
        assert_eq!(view.tasks_count(), 1);
        assert!(!view.tasks.loading);
    });
}

#[gpui::test]
fn clicking_a_row_shows_its_detail_and_cancel_asks_first(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let mut child = task(2, Some(1), TaskState::Done);
    child.report = Some("All done".into());
    show(&view, cx, vec![task(1, None, TaskState::Running), child]);
    let row = cx.debug_bounds("task-row-1").expect("the root's row");
    cx.simulate_click(row.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("task-detail").is_some());
    let cancel = cx
        .debug_bounds("task-cancel-1")
        .expect("an open task's cancel");
    cx.simulate_click(cancel.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert_eq!(view.tasks.confirm_cancel, Some(1));
        assert!(view.has_dialog());
        assert!(
            view.tasks.busy.is_empty(),
            "nothing is cancelled before the confirm"
        );
    });
    assert!(cx.debug_bounds("task-cancel-confirm").is_some());
    // A finished task offers no cancel.
    cx.update(|_, cx| view.update(cx, |view, cx| view.select_task(2, cx)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("task-cancel-2").is_none());
}

fn start_card(
    cx: &mut TestAppContext,
    window: gpui::Size<gpui::Pixels>,
    big: bool,
) -> gpui::Bounds<gpui::Pixels> {
    let (view, cx) = view(cx);
    if big {
        let mut look = view.read_with(cx, |view, _| view.look.clone());
        look.ui.size = 32.;
        cx.update(|_, cx| view.update(cx, |view, cx| view.set_look(look, cx)));
    }
    cx.simulate_resize(window);
    show(&view, cx, Vec::new());
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.open_task_start(
                TaskStartPrefill {
                    goal: "Add CSV export".into(),
                    ..TaskStartPrefill::default()
                },
                cx,
            );
            // The read the dialog asks for is answered here instead.
            let asked = view.tasks_ask(cx);
            view.tasks_answer(asked, Ok(loaded(Vec::new())), cx);
        })
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("task-start-roles").is_some(),
        "the role table shows"
    );
    assert!(
        cx.debug_bounds("task-start-limits").is_some(),
        "the limits show"
    );
    cx.debug_bounds("task-start-card")
        .expect("the start dialog")
}

#[gpui::test]
fn the_start_dialog_fits_a_narrow_window(cx: &mut TestAppContext) {
    let card = start_card(cx, size(px(420.), px(700.)), false);
    assert!(
        card.left() >= px(0.) && card.right() <= px(420.),
        "{card:?}"
    );
}

#[gpui::test]
fn the_start_dialog_starts_within_a_short_window_with_large_text(cx: &mut TestAppContext) {
    let card = start_card(cx, size(px(640.), px(400.)), true);
    // The overlay scrolls a tall card: its top stays reachable.
    assert!(card.top() >= px(0.), "{card:?}");
    assert!(card.right() <= px(640.), "{card:?}");
}

#[gpui::test]
fn the_prefill_goes_over_the_configured_limits(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.open_task_start(
            TaskStartPrefill {
                allowed_kinds: Some(vec![AgentKind::Codex]),
                goal: "Ship".into(),
                kind: Some(AgentKind::Codex),
                max_running: Some(5),
                // Out of range: clamped to at least 1.
                max_depth: Some(0),
                ..TaskStartPrefill::default()
            },
            cx,
        );
        assert_eq!(view.tab, Tab::Tasks);
        assert!(view.has_dialog());
        let asked = view.tasks_ask(cx);
        view.tasks_answer(asked, Ok(loaded(Vec::new())), cx);
        let dialog = view.tasks.start.as_ref().unwrap();
        assert_eq!(dialog.kind, AgentKind::Codex);
        let limits = dialog.limits.as_ref().unwrap();
        assert_eq!(limits.max_running, 5);
        assert_eq!(limits.max_total, 12, "from [tasks]");
        assert_eq!(limits.max_depth, 1);
        assert_eq!(limits.allowed_kinds, ["codex"]);
    });
}

#[gpui::test]
fn assigning_a_task_never_replaces_an_open_dialog(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.open_blank_task_start(cx);
        assert_eq!(view.tab, Tab::Tasks);
        let goal = view.tasks.start.as_ref().expect("dialog").goal.clone();
        view.open_blank_task_start(cx);
        assert_eq!(view.tasks.start.as_ref().expect("dialog").goal, goal);

        view.tasks.start = None;
        view.tasks.confirm_cancel = Some(1);
        view.open_blank_task_start(cx);
        assert!(view.tasks.start.is_none());
        assert_eq!(view.tasks.confirm_cancel, Some(1));
    });
}

/// Start stays off, and says why, until the repository is known; the
/// fields of the dialog take keys rather than the list.
#[gpui::test]
fn start_waits_for_the_repository_and_escape_closes(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            // Escape reaches the view through its focus, as after a click.
            window.focus(&view.focus, cx);
            view.open_task_start(
                TaskStartPrefill {
                    goal: "Ship".into(),
                    ..TaskStartPrefill::default()
                },
                cx,
            );
            let asked = view.tasks_ask(cx);
            view.tasks_answer(asked, Ok(loaded(Vec::new())), cx);
            view.submit_task_start(cx);
            let dialog = view.tasks.start.as_ref().unwrap();
            assert!(!dialog.starting);
            assert_eq!(
                dialog.problem.as_deref(),
                Some("The repository is still being read")
            );
        })
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert!(view.tasks.start.is_none());
        assert!(!view.has_dialog());
    });
}

type Answers = Rc<RefCell<Vec<crate::tasks::Result<()>>>>;

#[gpui::test]
fn a_command_asks_to_cancel_a_task_the_tab_has_not_loaded(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let new = NewTask {
        repo: "/repo/.git".into(),
        title: "Ship it".into(),
        prompt: "Ship it".into(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    };
    let root = store
        .insert_root(&new, &limits(), None, Utc::now())
        .unwrap();
    drop(store);
    let (view, cx) = view(cx);
    let answers = Answers::default();
    for id in [root, 999] {
        let answers = answers.clone();
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.tasks.config = Some(crate::config::Tasks::default());
                view.tasks.ledger = Some(path.clone());
                view.ask_cancel_task_by_id(id, move |asked| answers.borrow_mut().push(asked), cx);
            })
        });
        cx.run_until_parked();
    }
    assert!(matches!(
        answers.borrow()[..],
        [Ok(()), Err(crate::tasks::Error::NotFound { id: 999 })]
    ));
    view.update(cx, |view, _| {
        assert_eq!(view.tab, Tab::Tasks);
        assert_eq!(view.tasks.confirm_cancel, Some(root));
        assert!(
            view.tasks.busy.is_empty(),
            "nothing is cancelled before the confirm"
        );
    });
}

#[gpui::test]
fn a_command_cannot_cancel_a_task_that_ended(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    show(
        &view,
        cx,
        vec![
            task(1, None, TaskState::Running),
            task(2, Some(1), TaskState::Done),
        ],
    );
    let answers = Answers::default();
    view.update(cx, |view, cx| {
        for id in [2, 1] {
            let answers = answers.clone();
            view.ask_cancel_task_by_id(id, move |asked| answers.borrow_mut().push(asked), cx);
        }
        // Loaded tasks are answered at once, without a read.
        assert_eq!(view.tasks.confirm_cancel, Some(1));
    });
    assert!(matches!(
        answers.borrow()[..],
        [Err(crate::tasks::Error::NotOpen { id: 2 }), Ok(())]
    ));
}

/// A root started from the dialog in an app run with `HERDR_SESSION` is
/// recorded on that session, the one `ofa task spawn` identifies its
/// supervisor's pane by, not on `Local`.
#[test]
fn the_start_dialog_pins_the_session_as_spawn_does() {
    let env = |name: &str| (name == "HERDR_SESSION").then(|| OsString::from("work"));
    let pinned = OrchestratorView::pin_task_target(&ConnectTarget::Local, env).unwrap();
    assert_eq!(
        pinned,
        ConnectTarget::Session {
            name: "work".into(),
            development: false,
        }
    );
    assert_eq!(
        crate::orchestrator::place(&pinned),
        (None, Some("work".to_owned()))
    );
    assert_eq!(
        OrchestratorView::pin_task_target(&ConnectTarget::Local, |_| None),
        Some(ConnectTarget::Local)
    );
}
