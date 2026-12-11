//! The Security tab: visibility behind `[right_bar] security`, severity filtering,
//! and Fix-with-agent confirm dialog prefill.

use crate::{
    orchestrator::{
        Request, Timing,
        view::{
            Look, OrchestratorView,
            rows::Tab,
            security::{filter_alerts, prepare_fix_confirm},
        },
    },
    security::model::{Alert, Severity},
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

fn alert(severity: Severity, package: &str, advisory: &str) -> Alert {
    Alert {
        number: 42,
        severity,
        package: package.into(),
        ecosystem: "npm".into(),
        vulnerable: "< 4.17.21".into(),
        patched: Some("4.17.21".into()),
        manifest: "package.json".into(),
        advisory: advisory.into(),
        summary: "Issue".into(),
        created_at: None,
    }
}

#[gpui::test]
fn security_tab_stays_hidden_until_enabled_and_skips_fetch_when_hidden(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    view.update(cx, |view, cx| {
        assert!(
            !view.shown_tabs().contains(&Tab::Security),
            "off by default"
        );
        view.ensure_security(cx);
        assert!(!view.security.started, "does not read while hidden");
        assert!(!view.security.loading);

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

#[test]
fn filters_by_minimum_severity_and_prefills_fix_confirm_without_starting_run() {
    let alerts = vec![
        alert(Severity::Critical, "lodash", "GHSA-1111-2222-3333"),
        alert(Severity::High, "ws", "GHSA-4444-5555-6666"),
        alert(Severity::Low, "tiny", "GHSA-7777-8888-9999"),
    ];
    let high_plus = filter_alerts(&alerts, Some(Severity::High));
    assert_eq!(high_plus.len(), 2);
    assert_eq!(high_plus[0].package, "lodash");
    assert_eq!(high_plus[1].package, "ws");

    let confirm = prepare_fix_confirm("owner/app", &alerts[0]);
    assert_eq!(confirm.branch, "fix/dependabot-42");
    assert_eq!(
        confirm.prompt,
        "Fix Dependabot alert GHSA-1111-2222-3333: upgrade lodash to >= 4.17.21 in package.json"
    );
}
