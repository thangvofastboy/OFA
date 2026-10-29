use super::*;
use crate::{
    orchestrator::{Item, ItemKey, Provider, SourceKey},
    routines::{ItemQuery, Prefill},
};
use gpui::VisualTestContext;

fn issue(native_id: &str, labels: &[&str]) -> Item {
    let mut item = Item::stand_in(ItemKey {
        source: SourceKey {
            provider: Provider::Linear,
            host: "local".into(),
            repository: "/repo".into(),
        },
        native_id: native_id.into(),
    });
    item.state = "open".into();
    item.labels = labels.iter().map(|label| (*label).to_owned()).collect();
    item
}

fn prefill(issue: Option<&str>) -> Prefill {
    Prefill {
        company: "shop".into(),
        member: None,
        routine: Some("nightly".into()),
        issue: issue.and_then(ItemQuery::parse),
        prompt: "Triage the backlog".into(),
        kind: Some(AgentKind::Codex),
        model: Some("gpt-5".into()),
        persona: Some("code-reviewer"),
        host: None,
    }
}

fn view(
    cx: &mut TestAppContext,
) -> (
    gpui::Entity<OrchestratorView>,
    &mut VisualTestContext,
    tempfile::TempDir,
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
        ui: config.ui,
        mono: config.terminal,
    };
    let (view, cx) = cx.add_window_view(|_, cx| OrchestratorView::new(request, look, cx));
    (view, cx, dir)
}

#[gpui::test]
fn a_routine_opens_the_dialog_on_its_item_filled_in(cx: &mut TestAppContext) {
    let (view, cx, _dir) = view(cx);
    let ready = issue("b2", &["ready"]);
    let key = ready.key.canonical();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.items = Arc::new(vec![issue("b1", &[]), ready]);
            view.stage_routine(prefill(Some("label:ready")), window, cx);
        })
    });
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert!(view.routine.is_none(), "the dialog took the routine");
        let dialog = view.dialog.as_ref().unwrap();
        assert_eq!(dialog.item, key);
        assert_eq!(dialog.persona, Some("code-reviewer"));
        assert_eq!(dialog.kind, Some(AgentKind::Codex));
        assert_eq!(dialog.model.read(cx).text(), "gpt-5");
        assert_eq!(dialog.extra.read(cx).text(), "Triage the backlog");
        assert_eq!(
            dialog.routine.as_ref().and_then(|r| r.routine()),
            Some("nightly")
        );
    });
}

#[gpui::test]
fn without_a_match_the_routine_waits_for_the_user_to_pick(cx: &mut TestAppContext) {
    let (view, cx, _dir) = view(cx);
    let other = issue("b1", &[]);
    let key = other.key.canonical();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.items = Arc::new(vec![other]);
            view.stage_routine(prefill(Some("label:ready")), window, cx);
        })
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("orchestrator-routine").is_some());
    cx.update(|window, cx| {
        let view_ref = view.read(cx);
        assert!(view_ref.dialog.is_none());
        assert!(
            view_ref
                .routine
                .as_ref()
                .is_some_and(|waiting| waiting.missed)
        );
        // Picking an item opens its dialog filled in from the routine.
        view.update(cx, |view, cx| view.open_dispatch(key.clone(), window, cx));
        let view = view.read(cx);
        let dialog = view.dialog.as_ref().unwrap();
        assert_eq!(dialog.item, key);
        assert_eq!(dialog.extra.read(cx).text(), "Triage the backlog");
        assert!(view.routine.is_none());
    });
}

#[gpui::test]
fn a_routine_without_an_issue_asks_for_one(cx: &mut TestAppContext) {
    let (view, cx, _dir) = view(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.items = Arc::new(vec![issue("b1", &["ready"])]);
            view.stage_routine(prefill(None), window, cx);
        })
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("orchestrator-routine").is_some());
    let close = cx.debug_bounds("orchestrator-routine-close");
    cx.update(|_, cx| assert!(view.read(cx).dialog.is_none()));
    if let Some(close) = close {
        cx.simulate_click(close.center(), gpui::Modifiers::none());
        cx.update(|_, cx| assert!(view.read(cx).routine.is_none()));
    }
}
