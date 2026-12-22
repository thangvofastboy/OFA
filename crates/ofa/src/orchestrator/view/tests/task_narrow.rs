//! The orchestrator's Tasks sub-tab, headless: one summary card per root,
//! the picked one expanded in place, the "Open in a new tab" buttons, and
//! the message field emptied when another task is picked. Trees are handed
//! to the view directly; nothing reaches `herdr`, the app's ledger or a
//! real config.
#![allow(clippy::expect_used)]
use super::task_actions::{limits, shows, two_trees};
use super::tasks::view;
use crate::orchestrator::view::{
    Event, LiveAgent, OrchestratorView,
    rows::Tab,
    tasks::{Loaded, tree},
};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use herdr_client::protocol::AgentStatus;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, sync::Arc};

/// A view of the orchestrator, as narrow as its popup and tall enough
/// for an expanded tree.
fn narrow(cx: &mut TestAppContext) -> (Entity<OrchestratorView>, &mut VisualTestContext) {
    let (view, cx) = view(cx);
    cx.simulate_resize(size(px(480.), px(1400.)));
    (view, cx)
}

/// Hands `trees` to the view as a finished read, on the Tasks sub-tab.
fn show(view: &Entity<OrchestratorView>, cx: &mut VisualTestContext, trees: Vec<tree::Tree>) {
    view.update(cx, |view, cx| {
        view.tab = Tab::Tasks;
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

/// Records every event the view emits.
fn events(view: &Entity<OrchestratorView>, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<Event>>> {
    let events: Rc<RefCell<Vec<Event>>> = Rc::default();
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(view, move |_, event: &Event, _| {
            seen.borrow_mut().push(event.clone())
        })
        .detach();
    });
    events
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

fn opened(events: &RefCell<Vec<Event>>) -> Vec<i64> {
    events
        .borrow()
        .iter()
        .filter_map(|event| match event {
            Event::OpenTasksTab { root } => Some(*root),
            _ => None,
        })
        .collect()
}

#[gpui::test]
fn the_sub_tab_shows_a_card_per_root_and_expands_the_picked_one(cx: &mut TestAppContext) {
    let (view, cx) = narrow(cx);
    show(&view, cx, two_trees());
    assert!(shows(cx, "tasks-narrow".into()));
    assert!(
        !shows(cx, "tasks-strip".into()),
        "the wide strip is the tab's"
    );
    assert!(shows(cx, "task-card-5".into()));
    assert!(shows(cx, "task-card-1".into()));
    assert!(shows(cx, "tasks-waiting".into()), "root 5 has one waiting");
    assert!(shows(cx, "task-approval-7".into()));
    // The open root is expanded by default: its header, rows and detail.
    assert!(shows(cx, "tasks-progress".into()));
    assert!(shows(cx, "task-row-6".into()));
    assert!(!shows(cx, "task-row-2".into()), "a collapsed root's row");
    assert!(shows(cx, "task-detail-empty".into()));
    click(cx, "task-card-1");
    view.update(cx, |view, _| assert_eq!(view.tasks.root, Some(1)));
    assert!(shows(cx, "task-row-2".into()));
    assert!(!shows(cx, "task-row-6".into()));
    assert!(shows(cx, "task-card-5".into()), "its card stays listed");
    assert!(shows(cx, "task-approval-7".into()), "approvals stay pinned");
    // The detail is drawn below the expanded tree.
    click(cx, "task-row-2");
    let row = cx.debug_bounds("task-row-2").expect("the row");
    let detail = cx.debug_bounds("task-detail").expect("the detail");
    assert!(detail.top() >= row.bottom(), "{detail:?} below {row:?}");
}

#[gpui::test]
fn open_in_a_new_tab_asks_for_the_tasks_tab_on_a_root(cx: &mut TestAppContext) {
    let (view, cx) = narrow(cx);
    let events = events(&view, cx);
    show(&view, cx, two_trees());
    click(cx, "tasks-open-tab");
    assert_eq!(opened(&events), [5], "the header opens the shown root");
    click(cx, "task-card-open-1");
    assert_eq!(opened(&events), [5, 1]);
    view.update(cx, |view, _| {
        assert_eq!(view.tasks.root, None, "the card's button does not pick it");
    });
}

#[gpui::test]
fn an_empty_ledger_offers_no_tab_button(cx: &mut TestAppContext) {
    let (view, cx) = narrow(cx);
    show(&view, cx, Vec::new());
    assert!(!shows(cx, "tasks-open-tab".into()));
    assert!(!shows(cx, "tasks-waiting".into()));
}

#[gpui::test]
fn picking_another_task_empties_the_message_field(cx: &mut TestAppContext) {
    let (view, cx) = narrow(cx);
    let mut trees = two_trees();
    trees[0].tasks[0].pane = Some("p5".into());
    trees[0].tasks[1].pane = Some("p6".into());
    show(&view, cx, trees);
    view.update(cx, |view, cx| {
        let agent = |pane: &str| LiveAgent {
            endpoint: 0,
            host: None,
            session: None,
            workspace_id: "w1".into(),
            pane_id: pane.into(),
            status: AgentStatus::Working,
            title: None,
        };
        view.live = Arc::new(vec![agent("p5"), agent("p6")]);
        view.select_task(6, cx);
    });
    cx.run_until_parked();
    assert!(shows(cx, "task-message".into()));
    let text = |view: &Entity<OrchestratorView>, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, cx| {
            let input = view.tasks.message.as_ref().expect("the field");
            input.read(cx).text().to_owned()
        })
    };
    view.update(cx, |view, cx| {
        let input = view.tasks.message.clone().expect("the field");
        input.update(cx, |input, cx| input.set_text_selected("hello six", cx));
    });
    assert_eq!(text(&view, cx), "hello six");
    // A read that keeps #6 picked keeps its text; another task starts
    // empty.
    let mut trees = two_trees();
    trees[0].tasks[0].pane = Some("p5".into());
    trees[0].tasks[1].pane = Some("p6".into());
    show(&view, cx, trees);
    assert_eq!(text(&view, cx), "hello six");
    view.update(cx, |view, cx| view.select_task(5, cx));
    assert_eq!(text(&view, cx), "", "text for #6 never goes to #5");
}
