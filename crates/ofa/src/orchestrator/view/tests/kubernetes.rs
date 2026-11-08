//! The Kubernetes tab, without a cluster: its state is set by hand, so no
//! test ever runs kubectl.
use crate::{
    kube::{Action, Launch, Pod},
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

fn pod(name: &str, status: &str) -> Pod {
    Pod {
        name: name.into(),
        status: status.into(),
        ready: 1,
        containers: 1,
        restarts: 0,
        started: None,
    }
}

#[gpui::test]
fn the_tab_is_listed_only_while_its_icon_is_on(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        assert!(
            !view.shown_tabs().contains(&Tab::Kubernetes),
            "off by default"
        );
        let right_bar = crate::config::RightBar {
            kubernetes: true,
            ..Default::default()
        };
        view.set_right_bar(right_bar, cx);
        assert!(view.shown_tabs().contains(&Tab::Kubernetes));
    });
}

#[gpui::test]
fn a_pod_row_asks_the_window_for_its_logs(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let events: Rc<RefCell<Vec<Event>>> = Rc::default();
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &Event, _| {
            seen.borrow_mut().push(event.clone())
        })
        .detach();
    });
    view.update(cx, |view, cx| {
        // Set by hand, as if read: the tab never asks kubectl here.
        view.tab = Tab::Kubernetes;
        view.kubernetes.started = true;
        view.kubernetes.contexts = vec!["dev".into()];
        view.kubernetes.context = Some("dev".into());
        view.kubernetes.namespace = Some("default".into());
        view.kubernetes.pods = vec![
            pod("api-7d9", "Running"),
            pod("worker-1", "CrashLoopBackOff"),
        ];
        cx.notify();
    });
    cx.run_until_parked();
    let logs = cx.debug_bounds("kube-logs-1").unwrap();
    cx.simulate_click(logs.center(), Modifiers::default());
    let events = events.borrow();
    let launch = events.iter().find_map(|event| match event {
        Event::OpenKube(launch) => Some(launch.as_ref().clone()),
        _ => None,
    });
    assert_eq!(
        launch,
        Some(Launch {
            action: Action::Logs,
            context: "dev".into(),
            namespace: "default".into(),
            pod: "worker-1".into(),
        })
    );
}

#[gpui::test]
fn an_older_read_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        let first = view.kube_ask(cx);
        let second = view.kube_ask(cx);
        let stale: crate::kube::Result<_> = Ok(|kube: &mut super::super::kubernetes::Kube| {
            kube.pods = vec![pod("stale", "Running")];
        });
        assert!(!view.kube_answer(first, stale, cx));
        assert!(view.kubernetes.pods.is_empty() && view.kubernetes.loading);
        let fresh: crate::kube::Result<_> = Ok(|kube: &mut super::super::kubernetes::Kube| {
            kube.pods = vec![pod("fresh", "Running")];
        });
        assert!(view.kube_answer(second, fresh, cx));
        assert_eq!(&*view.kubernetes.pods[0].name, "fresh");
        assert!(!view.kubernetes.loading);
    });
}

#[gpui::test]
fn a_missing_kubectl_is_said_in_the_tab(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.tab = Tab::Kubernetes;
        view.kubernetes.started = true;
        let missing: crate::kube::Result<fn(&mut super::super::kubernetes::Kube)> =
            Err(crate::kube::Error::Missing);
        let asked = view.kube_ask(cx);
        view.kube_answer(asked, missing, cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("kube-error").is_some());
}

#[gpui::test]
fn the_listed_tabs_skip_a_hidden_tab_but_keep_the_one_shown(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, _| {
        view.tab = Tab::Databases;
        assert!(!view.shown_tabs().contains(&Tab::Kubernetes));
        // Opened through `show_kubernetes` while its icon is off.
        view.tab = Tab::Kubernetes;
        assert_eq!(view.shown_tabs().last(), Some(&Tab::Kubernetes));
    });
}

/// A read under way may be a just-chosen context's namespaces: Refresh
/// leaves it to finish rather than replace it with a pods read.
#[gpui::test]
fn refresh_waits_for_a_read_under_way(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.kubernetes.started = true;
        view.kubernetes.contexts = vec!["dev".into()];
        let asked = view.kube_ask(cx);
        view.refresh_kubernetes(cx);
        assert_eq!(view.kubernetes.asked, asked);
    });
}

/// Selected but off screen, as when the drawer closed: the pods are not
/// read again. There is no on-screen counterpart: a timer that fires would
/// run kubectl against the developer's real clusters.
#[gpui::test]
fn a_tab_off_screen_is_not_read_again(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let asked = view.update(cx, |view, cx| {
        view.tab = Tab::Kubernetes;
        view.kubernetes.started = true;
        view.kubernetes.contexts = vec!["dev".into()];
        view.kubernetes.context = Some("dev".into());
        view.kubernetes.namespace = Some("default".into());
        view.kubernetes.namespaces = vec!["default".into()];
        view.set_visible(false, cx);
        view.ensure_kubernetes(cx);
        view.kubernetes.asked
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(25));
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert_eq!(view.kubernetes.asked, asked));
}
