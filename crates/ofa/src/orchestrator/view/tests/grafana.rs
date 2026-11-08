//! The Grafana tab, without a Grafana: no test reaches a server, and the
//! token is never read here.
use crate::{
    grafana::Alert,
    orchestrator::{
        Request, Timing,
        view::{Look, OrchestratorView, rows::Tab},
    },
};
use gpui::{Entity, TestAppContext, VisualTestContext};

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

#[gpui::test]
fn the_tab_is_listed_only_while_its_icon_is_on(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        assert!(!view.shown_tabs().contains(&Tab::Grafana), "off by default");
        view.set_right_bar(
            crate::config::RightBar {
                grafana: true,
                ..Default::default()
            },
            cx,
        );
        assert!(view.shown_tabs().contains(&Tab::Grafana));
    });
}

/// With no server set, the tab says so and reads nothing.
#[gpui::test]
fn no_server_says_so_and_reads_nothing(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.tab = Tab::Grafana;
        view.ensure_grafana(cx);
        assert!(!view.grafana.loading, "nothing to read without a URL");
        let error = view.grafana.error.as_deref().unwrap_or_default();
        assert!(error.contains("Grafana URL"), "{error}");
    });
}

#[gpui::test]
fn an_older_read_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        let first = view.grafana_ask(cx);
        let second = view.grafana_ask(cx);
        let alert = |name: &str| Alert {
            name: name.into(),
            summary: String::new(),
            state: "active".into(),
            since: None,
        };
        assert!(!view.grafana_answer(first, Ok(vec![alert("stale")]), cx));
        assert!(view.grafana.alerts.is_empty());
        assert!(view.grafana_answer(second, Ok(vec![alert("fresh")]), cx));
        assert_eq!(view.grafana.alerts[0].name, "fresh");
    });
}

/// A new server drops what the old one answered.
#[gpui::test]
fn a_new_server_drops_the_old_answers(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.grafana.alerts = vec![Alert {
            name: "old".into(),
            summary: String::new(),
            state: "active".into(),
            since: None,
        }];
        view.set_grafana_url("https://grafana.example.com", cx);
        assert!(view.grafana.alerts.is_empty());
        assert_eq!(view.grafana.url, "https://grafana.example.com");
    });
}

/// Turning the icon off leaves its tab, so the tab stops reading.
#[gpui::test]
fn turning_the_icon_off_leaves_its_tab(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        let on = crate::config::RightBar {
            grafana: true,
            ..Default::default()
        };
        view.set_right_bar(on, cx);
        view.tab = Tab::Grafana;
        view.set_right_bar(crate::config::RightBar::default(), cx);
        assert_eq!(view.tab, Tab::Issues);
    });
}

/// A search and an alert read are fenced apart: neither drops the other.
#[gpui::test]
fn a_search_never_drops_an_alert_read(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        // Started, so making the field reads nothing of its own.
        view.grafana.started = true;
        view.ensure_grafana(cx);
        let asked = view.grafana_ask(cx);
        // An empty search ends at once and clears the old results.
        view.grafana.dashboards = vec![crate::grafana::Dashboard {
            title: "old".into(),
            url: "/d/old".into(),
        }];
        view.search_grafana(cx);
        assert!(view.grafana.dashboards.is_empty());
        assert!(!view.grafana.searching);
        assert!(view.grafana_answer(asked, Ok(Vec::new()), cx));
    });
}
