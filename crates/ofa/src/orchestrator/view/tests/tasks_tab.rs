//! The Tasks tab: its saved location, its kind on the command line, one
//! tab per workspace, restoring it, and the tasks-only view it hosts, which
//! never syncs GitHub, never leaves its Tasks screen and never takes a
//! routine meant for the orchestrator.
#![allow(clippy::expect_used)]
use super::tasks::task;
use crate::HerdrWindow;
use crate::browser::{Location, OrchestratorRepo, Scope, Store, TabId};
use crate::ledger::{Limits, NewTask, Store as Ledger, TaskState};
use crate::orchestrator::{
    Request, Timing,
    view::{
        Look, OrchestratorView,
        rows::Tab,
        tasks::{Loaded, tree},
    },
};
use chrono::Utc;
use gpui::{Entity, TestAppContext, VisualTestContext};
use herdr_client::ConnectTarget;
use std::{cell::RefCell, collections::BTreeMap, path::Path, rc::Rc, sync::Arc};

const CHECKOUT: &str = "/nonexistent/tasks-tab-test";

fn tasks_location() -> Location {
    Location::Tasks {
        repo: OrchestratorRepo::new(CHECKOUT.into()).unwrap(),
    }
}

fn orchestrator_location() -> Location {
    Location::Orchestrator {
        repo: OrchestratorRepo::new(CHECKOUT.into()).unwrap(),
    }
}

#[test]
fn a_tasks_tab_is_saved_with_its_checkout_and_drawn_by_the_app() {
    let saved = r#"{"kind":"tasks","repo":{"checkout":"/src/app"}}"#;
    let location: Location = serde_json::from_str(saved).unwrap();
    assert_eq!(
        location,
        Location::Tasks {
            repo: OrchestratorRepo::new("/src/app".into()).unwrap()
        }
    );
    assert_eq!(serde_json::to_string(&location).unwrap(), saved);
    assert!(!location.is_page());
    assert_eq!(location.page_url(), "about:blank");
    assert_eq!(location.default_title(), "Tasks");
    // A saved checkout is checked again as it is read.
    assert!(
        serde_json::from_str::<Location>(r#"{"kind":"tasks","repo":{"checkout":"rel"}}"#).is_err()
    );
    // An orchestrator tab saved before still reads as one.
    let older: Location =
        serde_json::from_str(r#"{"kind":"orchestrator","repo":{"checkout":"/src/app"}}"#).unwrap();
    assert!(matches!(older, Location::Orchestrator { .. }));
}

#[test]
fn a_closed_tasks_tab_reopens_as_the_one_already_open() {
    let mut store = Store::default();
    let scope = Scope::endpoint("local");
    let orchestrator = store
        .open(scope.clone(), "w", Some(orchestrator_location()), None)
        .unwrap();
    let first = store
        .open(scope.clone(), "w", Some(tasks_location()), None)
        .unwrap();
    let closed = store.get(first).cloned().unwrap();
    store.close(first);
    let again = store
        .open(scope.clone(), "w", Some(tasks_location()), None)
        .unwrap();
    assert_ne!(again, orchestrator);
    assert_eq!(store.reopen_page(closed), Some(again));
    assert_eq!(store.in_workspace(&scope, "w").count(), 2);
}

fn tasks_view(cx: &mut TestAppContext) -> (Entity<OrchestratorView>, &mut VisualTestContext) {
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
        let mut view = OrchestratorView::tasks_only(request, look, cx);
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

fn loaded(tasks: Vec<crate::ledger::Task>) -> Loaded {
    Loaded {
        defaults: Some(limits()),
        profiles: Vec::new(),
        roles: BTreeMap::new(),
        trees: vec![tree::Tree {
            limits: Some(limits()),
            tasks,
        }],
    }
}

type Answers = Rc<RefCell<Vec<crate::tasks::Result<()>>>>;

fn show_task(view: &Entity<OrchestratorView>, cx: &mut VisualTestContext, id: i64) -> Answers {
    let answers = Answers::default();
    let sink = answers.clone();
    view.update(cx, |view, cx| {
        view.show_task_by_id(id, move |shown| sink.borrow_mut().push(shown), cx)
    });
    cx.run_until_parked();
    answers
}

#[gpui::test]
fn a_tasks_only_view_has_no_worker_and_stays_on_its_tasks(cx: &mut TestAppContext) {
    let (view, cx) = tasks_view(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert!(view.tasks_only);
            assert!(view.service.is_none(), "no GitHub sync");
            assert_eq!(view.tab, Tab::Tasks);
            window.focus(&view.focus, cx);
        })
    });
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("shift-tab");
    view.update(cx, |view, _| assert_eq!(view.tab, Tab::Tasks));
}

#[gpui::test]
fn showing_a_loaded_task_picks_its_root_and_keeps_it_picked(cx: &mut TestAppContext) {
    let (view, cx) = tasks_view(cx);
    view.update(cx, |view, cx| {
        let asked = view.tasks_ask(cx);
        assert!(view.tasks_answer(
            asked,
            Ok(loaded(vec![
                task(1, None, TaskState::Running),
                task(2, Some(1), TaskState::Running),
            ])),
            cx,
        ));
    });
    for _ in 0..2 {
        let answers = show_task(&view, cx, 2);
        assert!(matches!(answers.borrow()[..], [Ok(())]));
        view.update(cx, |view, _| {
            assert_eq!(view.tasks.selected, Some(2), "a second call keeps it");
            assert_eq!(view.tasks.root, Some(1));
        });
    }
    // A read that no longer lists the root drops the pick.
    view.update(cx, |view, cx| {
        let asked = view.tasks_ask(cx);
        assert!(view.tasks_answer(asked, Ok(loaded(Vec::new())), cx));
        assert_eq!(view.tasks.root, None);
        assert_eq!(view.tasks.selected, None);
    });
}

/// A ledger at `path` holding a root and one child: their ids.
fn ledger_with_tree(path: &Path) -> (i64, i64) {
    let mut store = Ledger::open(path).unwrap();
    let new = |title: &str| NewTask {
        repo: "/repo/.git".into(),
        title: title.into(),
        prompt: title.into(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    };
    let root = store
        .insert_root(&new("Ship it"), &limits(), None, Utc::now())
        .unwrap();
    let child = store
        .insert_child(root, &new("Design"), None, Utc::now())
        .unwrap();
    (root, child.id)
}

/// Points `view` at the ledger in `path` and the built-in `[tasks]`, so no
/// read reaches the app's ledger or the user's config.
fn hermetic(view: &Entity<OrchestratorView>, cx: &mut VisualTestContext, path: &Path) {
    view.update(cx, |view, _| {
        view.tasks.config = Some(crate::config::Tasks::default());
        view.tasks.ledger = Some(path.to_owned());
    });
}

#[gpui::test]
fn showing_a_task_reads_the_ledger_for_one_not_loaded(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let (root, child) = ledger_with_tree(&path);
    let (view, cx) = tasks_view(cx);
    hermetic(&view, cx, &path);
    let answers = show_task(&view, cx, child);
    assert!(matches!(answers.borrow()[..], [Ok(())]));
    view.update(cx, |view, _| {
        assert_eq!(view.tasks.selected, Some(child));
        assert_eq!(view.tasks.root, Some(root));
        assert!(!view.tasks.loading, "the tree was read as well");
    });
    let missing = show_task(&view, cx, 9_999);
    assert!(matches!(
        missing.borrow()[..],
        [Err(crate::tasks::Error::NotFound { id: 9_999 })]
    ));
    view.update(cx, |view, _| assert_eq!(view.tasks.selected, Some(child)));
}

fn window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    cx.add_window_view(|window, cx| {
        let mut view = crate::sidebar::layout_tests::fixture_window(window, cx);
        let mut shown = serde_json::to_value(crate::sidebar::layout_tests::snapshot(1)).unwrap();
        shown["focused_workspace_id"] = "w0".into();
        view.live.snapshot = Some(Arc::new(serde_json::from_value(shown).unwrap()));
        // An explicit socket cannot run scripts; the local session can.
        view.endpoints[0].connection.target = ConnectTarget::Local;
        view
    })
}

/// The tabs of workspace `w0` that `location` matches.
fn tabs_of(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    wanted: fn(&Location) -> bool,
) -> Vec<TabId> {
    cx.update(|_, cx| {
        let scope = crate::browser::scope(&view.read(cx).endpoints[0]);
        cx.try_global::<Store>().map_or_else(Vec::new, |store| {
            store
                .in_workspace(&scope, "w0")
                .filter(|tab| tab.location.as_ref().is_some_and(wanted))
                .map(|tab| tab.id)
                .collect()
        })
    })
}

fn is_tasks(location: &Location) -> bool {
    matches!(location, Location::Tasks { .. })
}

fn open_tasks(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<TabId> {
    let opened = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_tasks_tab_in("w0".into(), Some(CHECKOUT.into()), window, cx)
        })
    });
    cx.run_until_parked();
    opened
}

fn poll(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.poll_orchestrators(window, cx)));
    cx.run_until_parked();
}

/// Tab `id`'s hosted view.
fn hosted(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    id: TabId,
) -> Entity<OrchestratorView> {
    view.read_with(cx, |view, _| view.orchestrators[&id].view.clone())
}

#[gpui::test]
fn a_workspace_has_one_tasks_tab_beside_its_orchestrator(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    // The focused workspace's, from the folder its new tabs start in.
    let first = cx
        .update(|window, cx| view.update(cx, |view, cx| view.open_tasks_tab(window, cx)))
        .expect("opened");
    cx.run_until_parked();
    assert_eq!(open_tasks(&view, cx), Some(first), "reopening focuses it");
    assert_eq!(tabs_of(&view, cx, is_tasks), [first]);
    let orchestrator = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_orchestrator_in("w0".into(), Some(CHECKOUT.into()), window, cx)
        })
    });
    let orchestrator = orchestrator.expect("opened");
    assert_ne!(orchestrator, first, "neither stands in for the other");
    assert_eq!(tabs_of(&view, cx, is_tasks), [first]);
    let tasks = hosted(&view, cx, first);
    let full = hosted(&view, cx, orchestrator);
    view.read_with(cx, |view, cx| {
        assert!(tasks.read(cx).tasks_only);
        assert!(!full.read(cx).tasks_only);
        let views: Vec<TabId> = view
            .orchestrator_views()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(views, [orchestrator], "a Tasks tab is no orchestrator");
    });
}

#[gpui::test]
fn a_restored_tasks_tab_gets_a_tasks_only_view(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let id = cx.update(|_, cx| {
        let scope = crate::browser::scope(&view.read(cx).endpoints[0]);
        Store::update(cx, |store| {
            store.open(scope, "w0", Some(tasks_location()), None)
        })
        .unwrap()
    });
    poll(&view, cx);
    let restored = hosted(&view, cx, id);
    view.read_with(cx, |_, cx| {
        let restored = restored.read(cx);
        assert!(restored.tasks_only);
        assert_eq!(restored.tab, Tab::Tasks);
    });
}

#[gpui::test]
fn a_shown_tasks_tab_alone_is_fed_and_reads_its_tasks(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (view, cx) = window(cx);
    let id = open_tasks(&view, cx).expect("opened");
    let tasks = hosted(&view, cx, id);
    hermetic(&tasks, cx, &dir.path().join("ledger.sqlite3"));
    poll(&view, cx);
    tasks.read_with(cx, |tasks, _| {
        assert!(tasks.visible, "the tick told it it is on screen");
        assert!(tasks.tasks.started, "and it read the ledger");
    });
}

#[gpui::test]
fn a_routine_waits_for_the_orchestrator_not_the_tasks_tab(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (view, cx) = window(cx);
    let id = open_tasks(&view, cx).expect("opened");
    let tasks = hosted(&view, cx, id);
    hermetic(&tasks, cx, &dir.path().join("ledger.sqlite3"));
    cx.update(|_, cx| {
        crate::routines::Staged::stage(
            ConnectTarget::Local,
            "w0".into(),
            crate::routines::Prefill {
                company: "acme".into(),
                member: None,
                routine: Some("nightly".into()),
                issue: None,
                prompt: String::new(),
                kind: None,
                model: None,
                persona: None,
                host: None,
            },
            cx,
        );
    });
    poll(&view, cx);
    assert!(
        cx.update(|_, cx| crate::routines::Staged::any(cx)),
        "the Tasks tab left it staged"
    );
    let orchestrator = cx
        .update(|window, cx| {
            view.update(cx, |view, cx| {
                view.open_orchestrator_in("w0".into(), Some(CHECKOUT.into()), window, cx)
            })
        })
        .expect("opened");
    poll(&view, cx);
    let full = hosted(&view, cx, orchestrator);
    full.read_with(cx, |full, _| assert!(full.routine.is_some()));
    assert!(!cx.update(|_, cx| crate::routines::Staged::any(cx)));
}

#[gpui::test]
fn the_narrow_sub_tab_opens_the_tasks_tab_on_a_root(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let (root, _) = ledger_with_tree(&path);
    let (view, cx) = window(cx);
    let id = open_tasks(&view, cx).expect("opened");
    let tasks = hosted(&view, cx, id);
    hermetic(&tasks, cx, &path);
    let orchestrator = cx
        .update(|window, cx| {
            view.update(cx, |view, cx| {
                view.open_orchestrator_in("w0".into(), Some(CHECKOUT.into()), window, cx)
            })
        })
        .expect("opened");
    view.update(cx, |view, _| {
        view.orchestrator_events.push((
            orchestrator,
            crate::orchestrator::Event::OpenTasksTab { root },
        ));
    });
    poll(&view, cx);
    assert_eq!(
        tabs_of(&view, cx, is_tasks),
        [id],
        "the open one comes forward"
    );
    tasks.read_with(cx, |tasks, _| {
        assert_eq!(tasks.tasks.root, Some(root));
        assert_eq!(tasks.tasks.selected, Some(root));
        assert!(tasks.visible);
    });
}
