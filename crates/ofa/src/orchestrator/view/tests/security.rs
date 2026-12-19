//! The Security tab, without GitHub: no test reaches a server, and the view
//! has no token, so a read that would ask GitHub never starts.
use crate::{
    orchestrator::{
        Event, Request, Timing,
        view::{Look, OrchestratorView, rows::Tab},
    },
    security::{Alert, Alerts, Last, Repo, Severity},
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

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

fn alert(number: u64, severity: Severity, package: &str) -> Alert {
    Alert {
        number,
        severity,
        package: package.into(),
        ecosystem: "npm".into(),
        vulnerable: "< 4.17.21".into(),
        patched: Some("4.17.21".into()),
        manifest: "package.json".into(),
        advisory: "GHSA-35jh-r3h4-6jhm".into(),
        summary: String::new(),
        created_at: None,
    }
}

fn repo(name: &str, alerts: Vec<Alert>) -> Repo {
    Repo {
        name: name.into(),
        alerts: Ok(Alerts::Open {
            total: alerts.len() as u64,
            alerts,
        }),
    }
}

#[gpui::test]
fn the_tab_is_listed_only_while_its_icon_is_on(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        assert!(
            !view.shown_tabs().contains(&Tab::Security),
            "off by default"
        );
        view.set_right_bar(
            crate::config::RightBar {
                security: true,
                ..Default::default()
            },
            cx,
        );
        assert!(view.shown_tabs().contains(&Tab::Security));
    });
}

/// Signed out, the tab says so and asks GitHub nothing.
#[gpui::test]
fn signed_out_reads_nothing(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        view.tab = Tab::Security;
        view.ensure_security(cx);
        assert!(view.security.started);
        assert!(!view.security.loading, "nothing to read without a token");
        assert!(view.security.repos.is_empty());
    });
}

#[gpui::test]
fn a_hidden_tab_never_reads(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        // The tab is chosen but its icon is off, and the view is on screen.
        view.tab = Tab::Security;
        view.visible = true;
        let asked = view.security.asked;
        view.security_tick(cx);
        assert_eq!(view.security.asked, asked);
    });
}

#[gpui::test]
fn an_older_read_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        let first = view.security_ask(cx);
        let second = view.security_ask(cx);
        let fresh = vec![repo("octo/a", vec![alert(1, Severity::High, "lodash")])];
        assert!(view.security_answer(second, fresh, None, cx));
        assert!(!view.security_answer(first, Vec::new(), None, cx));
        assert_eq!(view.security.repos.len(), 1);
        assert!(!view.security.loading);
        assert_eq!(view.security_count(), 1);
    });
}

#[gpui::test]
fn a_read_is_kept_for_the_cli(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        let asked = view.security_ask(cx);
        let read = vec![
            repo("octo/a", vec![alert(1, Severity::Low, "minimist")]),
            Repo {
                name: "octo/b".into(),
                alerts: Err(Arc::new(crate::Error::GitHubStatus(502))),
            },
        ];
        view.security_answer(asked, read, None, cx);
        let last = cx.global::<Last>();
        assert!(last.read_at.is_some());
        let names: Vec<&str> = last.repos.iter().map(|repo| repo.name.as_str()).collect();
        assert_eq!(names, ["octo/a", "octo/b"]);
    });
}

/// A spent quota pauses every read, the periodic one and Refresh alike,
/// until GitHub said; then the next is due.
#[gpui::test]
fn github_s_cooldown_is_honoured(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        let asked = view.security_ask(cx);
        let wait = Duration::from_secs(300);
        view.security_answer(asked, Vec::new(), Some(wait), cx);
        let now = Instant::now();
        assert!(!view.security_due(now));
        let before = view.security.asked;
        view.read_security(cx);
        assert_eq!(view.security.asked, before, "paused: nothing asked");
        assert!(!view.security_due(now + wait), "the interval is longer");
        assert!(view.security_due(now + crate::security::INTERVAL + wait));
    });
}

#[gpui::test]
fn the_severity_pills_narrow_the_list_and_the_fix_prompt_follows(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let events = Rc::new(RefCell::new(Vec::new()));
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &Event, _| {
            seen.borrow_mut().push(event.clone())
        })
        .detach()
    });
    view.update(cx, |view, cx| {
        let asked = view.security_ask(cx);
        let alerts = vec![
            alert(1, Severity::Critical, "lodash"),
            alert(2, Severity::Moderate, "minimist"),
        ];
        view.security_answer(asked, vec![repo("octo/a", alerts)], None, cx);
        assert_eq!(view.security_count(), 2);
        view.security.min = Some(Severity::High);
        assert_eq!(view.security_count(), 1);
        view.security.min = Some(Severity::Low);
        // The second listed is the moderate one.
        view.fix_alert(0, 1, cx);
        // Out of range asks nothing.
        view.fix_alert(0, 5, cx);
    });
    cx.run_until_parked();
    let events = events.borrow();
    assert_eq!(events.len(), 1);
    match &events[0] {
        Event::FixAlert { prompt } => assert_eq!(
            prompt,
            "Fix Dependabot alert GHSA-35jh-r3h4-6jhm: upgrade minimist to >= 4.17.21 in package.json"
        ),
        event => panic!("{event:?}"),
    }
}

/// The tab reads the github.com repositories of the sources, once each;
/// other hosts and Linear are left out.
#[cfg(unix)]
#[test]
fn only_github_com_sources_are_read() {
    use crate::orchestrator::{Provider, Snapshot, SourceKey, SourceStatus, SyncState};
    let source = |provider, host: &str, repository: &str| SourceStatus {
        key: SourceKey {
            provider,
            host: host.into(),
            repository: repository.into(),
        },
        state: SyncState::Syncing,
    };
    let snapshot = Snapshot {
        sources: vec![
            source(Provider::Github, "github.com", "octo/a"),
            source(Provider::Github, "github.com", "Octo/A"),
            source(Provider::Github, "git.example.com", "octo/b"),
            source(Provider::Linear, "linear.app", "team/x"),
            source(Provider::Github, "github.com", "octo/c"),
        ],
        ..Default::default()
    };
    assert_eq!(
        crate::orchestrator::view::security::repositories(&snapshot),
        ["octo/a", "octo/c"]
    );
}
