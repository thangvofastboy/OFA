use super::*;
use crate::orchestrator::{
    Request, Timing,
    view::{Look, OrchestratorView},
};
use std::sync::Arc;

#[gpui::test]
fn the_unread_filter_keeps_only_items_that_changed_since_they_were_seen(
    cx: &mut gpui::TestAppContext,
) {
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
    let old = item(Provider::Github, "1", "Seen", "2026-10-01T00:00:00Z");
    let fresh = item(Provider::Github, "2", "New", "2026-10-02T00:00:00Z");
    let (old_key, fresh_key) = (old.key.canonical(), fresh.key.canonical());
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.items = Arc::new(vec![old.clone(), fresh.clone()]);
            view.seen
                .start([(old_key.clone(), old.updated_at.unwrap())]);
            view.refresh_rows();
            assert_eq!(view.issue_rows.len(), 2);
            assert!(!view.unread(&old) && view.unread(&fresh));
            view.unread_only = true;
            view.refresh_rows();
            assert_eq!(view.issue_rows.len(), 1);
            assert_eq!(
                view.snapshot.items[view.issue_rows[0].item].key.canonical(),
                fresh_key
            );
            cx.notify();
        })
    });
}
