use crate::orchestrator::view::rows::Tab;

#[test]
fn skills_is_a_tab_and_every_category_is_named() {
    use crate::skill_library::Category;
    assert!(Tab::ALL.contains(&Tab::Skills));
    assert_eq!(Tab::Skills.label(), "Skills");
    let names: std::collections::HashSet<_> = Category::ALL
        .iter()
        .map(|category| category.label())
        .collect();
    assert_eq!(names.len(), Category::ALL.len());
}

#[gpui::test]
fn the_skills_tab_draws_the_library(cx: &mut gpui::TestAppContext) {
    use crate::orchestrator::{
        Request, Timing,
        view::{Look, OrchestratorView},
    };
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
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.tab = Tab::Skills;
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("orchestrator-skills").is_some());
}
