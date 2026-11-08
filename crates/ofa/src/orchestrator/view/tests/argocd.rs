//! The Argo CD tab, without Argo CD: its state is set by hand, so no test
//! ever runs argocd.
use crate::{
    argocd::{Action, App, Health, Launch, SyncState},
    orchestrator::{
        Request, Timing,
        view::{Event, Look, OrchestratorView, rows::Tab},
    },
};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use std::{cell::RefCell, rc::Rc};

fn view(cx: &mut TestAppContext) -> (Entity<OrchestratorView>, &mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let request = Request {
        target: herdr_client::ConnectTarget::Local,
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
    cx.add_window_view(|_, cx| OrchestratorView::new(request, look, cx))
}

fn app(name: &str) -> App {
    App {
        name: name.into(),
        project: "default".into(),
        revision: "main".into(),
        namespace: name.into(),
        sync: SyncState::OutOfSync,
        health: Health::Degraded,
    }
}

fn collect(cx: &mut TestAppContext, view: &Entity<OrchestratorView>) -> Rc<RefCell<Vec<Event>>> {
    let events: Rc<RefCell<Vec<Event>>> = Rc::default();
    let seen = events.clone();
    cx.update(|cx| {
        cx.subscribe(view, move |_, event: &Event, _| {
            seen.borrow_mut().push(event.clone())
        })
        .detach();
    });
    events
}

fn opened(events: &Rc<RefCell<Vec<Event>>>) -> Vec<Launch> {
    events
        .borrow()
        .iter()
        .filter_map(|event| match event {
            Event::OpenArgo(launch) => Some(launch.as_ref().clone()),
            _ => None,
        })
        .collect()
}

#[gpui::test]
fn sync_takes_two_clicks_and_details_takes_one(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let events = collect(cx, &view);
    view.update(cx, |view, cx| {
        view.tab = Tab::ArgoCd;
        view.argocd.started = true;
        view.argocd.apps = vec![app("api")];
        cx.notify();
    });
    cx.run_until_parked();
    let sync = cx.debug_bounds("argocd-sync-0").unwrap();
    cx.simulate_click(sync.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(opened(&events).is_empty(), "the first click only arms it");
    assert_eq!(
        view.read_with(cx, |view, _| view.argocd.confirm_sync.clone()),
        Some("api".into())
    );

    let sync = cx.debug_bounds("argocd-sync-0").unwrap();
    cx.simulate_click(sync.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(
        opened(&events),
        [Launch {
            action: Action::Sync,
            app: "api".into()
        }]
    );

    let details = cx.debug_bounds("argocd-details-0").unwrap();
    cx.simulate_click(details.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(opened(&events).last().unwrap().action, Action::Details);
}

#[gpui::test]
fn leaving_the_tab_disarms_a_pending_sync(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.tab = Tab::ArgoCd;
        view.argocd.started = true;
        view.argocd.confirm_sync = Some("api".into());
        view.select_tab(Tab::Issues, cx);
        assert!(view.argocd.confirm_sync.is_none());
    });
}

#[gpui::test]
fn an_older_read_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        let first = view.argo_ask(cx);
        let second = view.argo_ask(cx);
        assert!(!view.argo_answer(first, Ok(vec![app("stale")]), cx));
        assert!(view.argocd.apps.is_empty() && view.argocd.loading);
        assert!(view.argo_answer(second, Ok(vec![app("fresh")]), cx));
        assert_eq!(view.argocd.apps[0].name, "fresh");
        assert!(!view.argocd.loading);
    });
}

/// A sync armed before a read is disarmed by it: the app may have moved on.
#[gpui::test]
fn a_read_disarms_a_pending_sync(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.argocd.confirm_sync = Some("api".into());
        let asked = view.argo_ask(cx);
        assert!(view.argo_answer(asked, Ok(vec![app("api")]), cx));
        assert!(view.argocd.confirm_sync.is_none());
    });
}

#[gpui::test]
fn the_tab_is_listed_only_while_its_icon_is_on(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        assert!(!view.shown_tabs().contains(&Tab::ArgoCd));
        view.set_right_bar(
            crate::config::RightBar {
                argocd: true,
                ..Default::default()
            },
            cx,
        );
        assert!(view.shown_tabs().contains(&Tab::ArgoCd));
    });
}

#[gpui::test]
fn a_tab_off_screen_is_not_read_again(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let asked = view.update(cx, |view, cx| {
        view.tab = Tab::ArgoCd;
        view.argocd.started = true;
        view.set_visible(false, cx);
        view.ensure_argocd(cx);
        view.argocd.asked
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(65));
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert_eq!(view.argocd.asked, asked));
}

#[gpui::test]
fn closing_the_drawer_disarms_a_pending_sync(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.set_visible(true, cx);
        view.argocd.confirm_sync = Some("api".into());
        view.set_visible(false, cx);
        assert!(view.argocd.confirm_sync.is_none());
    });
}
