use super::*;
use crate::orchestrator::{Item, ItemKey, Provider, SourceKey};

fn issue() -> Item {
    let mut item = Item::stand_in(ItemKey {
        source: SourceKey {
            provider: Provider::Linear,
            host: "local".into(),
            repository: "/repo".into(),
        },
        native_id: "child".into(),
    });
    item.parent_id = Some("epic".into());
    item.blocked_by = vec!["b1".into()];
    item
}

#[gpui::test]
fn the_dialog_picks_a_persona_and_switches_context_off(cx: &mut TestAppContext) {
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
        ui: config.ui,
        mono: config.terminal,
    };
    let (view, cx) = cx.add_window_view(|_, cx| OrchestratorView::new(request, look, cx));
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let item = issue();
            let key = item.key.canonical();
            view.snapshot.items = Arc::new(vec![item]);
            let field = cx.new(SearchInput::new);
            view.dialog = Some(Dialog {
                item: key,
                profile: None,
                persona: None,
                context: true,
                kind: Some(AgentKind::Claude),
                branch: field.clone(),
                extra: field.clone(),
                model: field,
                host: None,
                problem: None,
                review: false,
                routine: None,
            });
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("orchestrator-persona-none").is_some());
    let chip = cx
        .debug_bounds("orchestrator-persona-code-reviewer")
        .unwrap();
    cx.simulate_click(chip.center(), gpui::Modifiers::none());
    let toggle = cx.debug_bounds("orchestrator-dispatch-context").unwrap();
    cx.simulate_click(toggle.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let dialog = view.read(cx).dialog.as_ref().unwrap();
        assert_eq!(dialog.persona, Some("code-reviewer"));
        assert!(!dialog.context);
    });
}
