//! Dispatching again after a run ended opens the dialog with the note and a
//! branch no other branch has, and refuses a run still working.
use super::*;
use crate::orchestrator::{
    Request, RetryRefusal, Timing,
    view::{Look, OrchestratorView, retry::fresh_branch},
};
use gpui::TestAppContext;
use std::sync::Arc;

#[test]
fn a_fresh_branch_skips_the_ones_taken() {
    let taken = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    assert_eq!(fresh_branch("b", &taken(&[])), "b");
    assert_eq!(fresh_branch("b", &taken(&["b"])), "b-2");
    assert_eq!(fresh_branch("b", &taken(&["b", "b-2", "b-3"])), "b-4");
    assert_eq!(fresh_branch("b", &taken(&["b-2"])), "b");
}

#[gpui::test]
fn retry_opens_the_dialog_for_an_ended_run_and_refuses_a_live_one(cx: &mut TestAppContext) {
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
    let issue = item(Provider::Github, "377", "Icons", "2026-10-04T00:00:00Z");
    let ended = run("old", &issue, RunState::Failed, "2026-10-04T00:00:00Z");
    let live = run("now", &issue, RunState::Running, "2026-10-05T00:00:00Z");
    let branch = crate::orchestrator::naming::branch(&issue);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.items = Arc::new(vec![issue.clone()]);
            view.recorded_runs = Arc::new(vec![ended, live]);
            view.snapshot.branches = Arc::new(vec![branch.clone()]);
            view.refresh_rows();
            assert_eq!(
                view.retry_run("missing", "", window, cx),
                Err(RetryRefusal::NotFound("missing".into()))
            );
            assert_eq!(
                view.retry_run("now", "", window, cx),
                Err(RetryRefusal::Live("now".into()))
            );
            assert!(view.dialog.is_none(), "a refusal opens no dialog");
            view.retry_run("old", "earlier: boom", window, cx).unwrap();
            let (shown, extra) = view.dialog_texts(cx).unwrap();
            assert_eq!(extra, "earlier: boom");
            assert_eq!(shown, format!("{branch}-2"));
        })
    });
}
