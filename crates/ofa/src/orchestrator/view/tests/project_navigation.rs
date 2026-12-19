use super::*;
use crate::orchestrator::{LinearMeta, view::rows::LinearViewMode};
use gpui::TestAppContext;
use std::sync::Arc;

#[gpui::test]
fn opening_a_searched_project_shows_its_issues(cx: &mut TestAppContext) {
    let (view, cx) = linear::open(Provider::Linear, None, cx);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let mut issue = item(
                Provider::Linear,
                "ENG-1",
                "Fix login",
                "2026-10-04T00:00:00Z",
            );
            issue.linear = Some(LinearMeta {
                project: Some("Core".into()),
                ..LinearMeta::default()
            });
            view.snapshot.items = Arc::new(vec![issue]);
            view.detail = None;
            view.filters.provider = Some(Provider::Linear);
            view.linear_ui.selected_teams.clear();
            view.linear_ui.view_mode = LinearViewMode::Projects;
            view.search
                .update(cx, |search, cx| search.set_text_selected("Core", cx));
            view.refresh_rows();
            cx.notify();
        });
    });
    cx.run_until_parked();
    linear::click(cx, "linear-project-row-0");
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert_eq!(view.linear_ui.view_mode, LinearViewMode::Issues);
        assert_eq!(view.linear_ui.project.as_deref(), Some("Core"));
        assert!(view.query.is_empty());
        assert!(view.linear_ui.menu.is_none());
        assert_eq!(view.issue_rows.len(), view.snapshot.items.len());
    });
}
