//! A Linear issue's buttons: every change asks first, and the buttons that
//! need Claude are off while `claude` is known to be missing.
use super::*;
use crate::orchestrator::{
    LinearAsk, Request, Timing,
    actions::LinearKind,
    view::{Detail, DetailTab, Look, OrchestratorView, dispatch::Confirm},
};
use gpui::{Modifiers, TestAppContext, VisualTestContext};
use std::sync::Arc;

/// A window on a Linear issue's Details tab.
pub(super) fn open(
    provider: Provider,
    claude_available: Option<bool>,
    cx: &mut TestAppContext,
) -> (gpui::Entity<OrchestratorView>, &mut VisualTestContext) {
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
    let (view, cx) = cx.add_window_view(|_, cx| OrchestratorView::new(request, look, cx));
    let issue = item(provider, "ENG-12", "Fix login", "2026-10-04T00:00:00Z");
    let key = issue.key.canonical();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.items = Arc::new(vec![issue]);
            view.snapshot.claude_available = claude_available;
            view.detail = Some(Detail {
                key,
                tab: DetailTab::Details,
            });
            cx.notify();
        })
    });
    cx.run_until_parked();
    (view, cx)
}

pub(super) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_status_button_asks_before_anything_is_sent(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, None, cx);
    click(cx, "orchestrator-linear-done");
    let confirm = cx.update(|_, cx| view.read(cx).confirm.clone());
    assert!(
        matches!(
            confirm,
            Some(Confirm::LinearState { kind: LinearKind::Completed, ref identifier, .. })
                if identifier == "ENG-12"
        ),
        "{confirm:?}"
    );
    // Asking is not acting: no outcome yet, and the confirmation is the
    // only thing that can start the change.
    let notice = cx.update(|_, cx| view.read(cx).notice.is_some());
    assert!(!notice);
}

#[gpui::test]
fn asking_claude_first_asks_for_the_users_agreement(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, None, cx);
    click(cx, "orchestrator-linear-brief");
    let confirm = cx.update(|_, cx| view.read(cx).confirm.clone());
    assert!(
        matches!(
            confirm,
            Some(Confirm::LinearAi {
                ask: LinearAsk::Brief,
                ..
            })
        ),
        "{confirm:?}"
    );
}

#[gpui::test]
fn the_claude_buttons_do_nothing_while_claude_is_missing(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, Some(false), cx);
    click(cx, "orchestrator-linear-related");
    click(cx, "orchestrator-linear-brief");
    assert!(cx.update(|_, cx| view.read(cx).confirm.is_none()));
    // The state buttons still work.
    click(cx, "orchestrator-linear-started");
    assert!(cx.update(|_, cx| view.read(cx).confirm.is_some()));
}

#[gpui::test]
fn other_providers_have_no_linear_buttons(cx: &mut TestAppContext) {
    let (_view, cx) = open(Provider::Github, None, cx);
    assert!(cx.debug_bounds("orchestrator-linear-done").is_none());
    assert!(cx.debug_bounds("orchestrator-linear-brief").is_none());
}

#[gpui::test]
fn the_new_issue_dialog_wants_a_title_and_takes_the_escape_key(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, None, cx);
    click(cx, "orchestrator-linear-new");
    assert!(cx.update(|_, cx| view.read(cx).linear_create.is_some()));
    // Create with no title keeps the dialog open and says why.
    click(cx, "orchestrator-linear-create-submit");
    assert!(cx.update(|_, cx| view.read(cx).linear_create.is_some()));
    cx.simulate_keystrokes("escape");
    assert!(cx.update(|_, cx| view.read(cx).linear_create.is_none()));
    // Escape closed the dialog, not the issue behind it.
    assert!(cx.update(|_, cx| view.read(cx).detail.is_some()));
}
