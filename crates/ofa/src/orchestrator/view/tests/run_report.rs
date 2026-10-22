//! The comment that reports an agent's run to Linear, and the button that
//! opens it.
use super::linear::{click, open};
use super::*;
use crate::orchestrator::{Owner, Run, RunState, Workspace, view::run_report::report_text};
use gpui::TestAppContext;
use std::sync::Arc;

fn finished_run(item_key: &str) -> Run {
    Run {
        id: "r1".into(),
        item_key: item_key.into(),
        workspace: Some(Workspace {
            backend: Backend::Herdr,
            id: "w1".into(),
            host: None,
            path: None,
            branch: "eng-12-fix-login".into(),
        }),
        agent: "claude".into(),
        model: Some("opus".into()),
        state: RunState::Completed,
        message: Some("  tests pass  ".into()),
        session_id: None,
        started_at: Utc::now(),
        updated_at: Utc::now(),
        owner: Owner::HerdrGpui,
    }
}

#[test]
fn the_report_states_the_outcome_branch_agent_and_the_runs_note() {
    let text = report_text(&finished_run("k"));
    assert!(text.starts_with("Agent run finished."), "{text}");
    assert!(text.contains("Branch: eng-12-fix-login"));
    assert!(text.contains("Agent: claude (opus)"));
    assert!(text.contains("Note: tests pass"));
}

#[test]
fn a_failed_or_stopped_run_is_reported_as_such_and_the_note_is_bounded() {
    let mut run = finished_run("k");
    run.state = RunState::Failed;
    run.message = Some("x".repeat(1000));
    let text = report_text(&run);
    assert!(text.starts_with("Agent run failed."));
    assert!(text.lines().last().unwrap().chars().count() <= "Note: ".len() + 300);
    run.state = RunState::Cancelled;
    assert!(report_text(&run).starts_with("Agent run was stopped."));
}

#[gpui::test]
fn the_button_shows_only_for_an_issue_with_a_run_and_opens_the_comment_dialog(
    cx: &mut TestAppContext,
) {
    let (view, cx) = open(Provider::Linear, None, cx);
    assert!(cx.debug_bounds("orchestrator-linear-report").is_none());

    let key = cx.update(|_, cx| view.read(cx).snapshot.items[0].key.canonical());
    view.update(cx, |view, cx| {
        view.snapshot.runs = Arc::new(vec![finished_run(&key)]);
        cx.notify();
    });
    cx.run_until_parked();
    click(cx, "orchestrator-linear-report");
    // The dialog is open and nothing was sent: the user still has to press Comment.
    assert!(cx.update(|_, cx| view.read(cx).linear_create.is_some()));
    assert!(cx.update(|_, cx| view.read(cx).notice.is_none()));
}
