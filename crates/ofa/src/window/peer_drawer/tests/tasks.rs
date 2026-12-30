use super::*;
use crate::window::peer_drawer::tasks::{confirm_for_action, next_profile, raised_limits};

fn sample_limits() -> PeerTaskLimits {
    PeerTaskLimits {
        allowed_kinds: vec!["claude".into()],
        allowed_profiles: vec!["default".into()],
        budget_micro_usd: Some(2_000_000),
        max_depth: 2,
        max_running: 2,
        max_total: 5,
    }
}

#[test]
fn task_helpers_raise_limits_pick_profile_and_sanitize_confirm() {
    let was = sample_limits();
    let raised = raised_limits(&was);
    assert_eq!(raised.max_running, 3);
    assert_eq!(raised.max_total, 7);
    assert_eq!(raised.max_depth, was.max_depth);
    assert_eq!(raised.allowed_kinds, was.allowed_kinds);
    assert_eq!(raised.budget_micro_usd, was.budget_micro_usd);

    let task = PeerTask {
        id: 11,
        kind: "claude".into(),
        profile: "default".into(),
        state: "running".into(),
        title: "Fix\nbug\x07".into(),
        ..PeerTask::default()
    };
    assert_eq!(
        next_profile(&task, &["default".into(), "work".into()]),
        Some("work".into())
    );
    assert_eq!(
        next_profile(&task, &["default".into()]),
        Some("auto".into())
    );
    assert_eq!(next_profile(&task, &[]), None);

    let confirm = confirm_for_action("dev\nbox", &task, TaskAction::Cancel { id: 11 });
    assert!(!confirm.detail.chars().any(char::is_control));
    assert!(confirm.detail.contains("#11"));
    assert_eq!(confirm.title, "Cancel task #11");
    assert_eq!(
        (confirm.cancel_label, confirm.confirm_label),
        ("Keep task", "Cancel task")
    );
    assert!(confirm.danger());
    assert!(matches!(
        confirm.action,
        ConfirmKind::TaskAction(TaskAction::Cancel { id: 11 })
    ));
}

#[gpui::test]
fn tasks_panel_renders_expected_action_buttons_by_state(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(1000.), px(700.)));
    view.update(cx, |this, cx| {
        let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
        drawer.section = PeerSection::Tasks;
        drawer.snapshot.tasks = PeerTasksView {
            limits_by_root: [(1, sample_limits())].into_iter().collect(),
            profiles: vec!["default".into(), "alt".into()],
            tasks: vec![
                PeerTask {
                    id: 1,
                    root_id: 1,
                    parent_id: None,
                    depth: 0,
                    kind: "claude".into(),
                    profile: "default".into(),
                    role: "lead".into(),
                    state: "running".into(),
                    title: "Root task".into(),
                    ..PeerTask::default()
                },
                PeerTask {
                    id: 2,
                    root_id: 1,
                    parent_id: Some(1),
                    depth: 1,
                    state: "awaiting_approval".into(),
                    title: "Needs approval".into(),
                    ..PeerTask::default()
                },
                PeerTask {
                    id: 3,
                    root_id: 1,
                    parent_id: Some(1),
                    depth: 1,
                    retried: false,
                    state: "failed".into(),
                    title: "Failed task".into(),
                    ..PeerTask::default()
                },
            ],
        };
        this.peer_drawer = Some(drawer);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));

    for present in [
        "peer-tasks-panel",
        "peer-task-row-0",
        "peer-task-1-cancel",
        "peer-task-1-limits",
        "peer-task-1-profile",
        "peer-task-2-approve",
        "peer-task-2-cancel",
        "peer-task-3-retry",
    ] {
        assert!(
            cx.debug_bounds(present).is_some(),
            "expected selector {present}"
        );
    }
    for absent in [
        "peer-task-1-approve",
        "peer-task-1-retry",
        "peer-task-3-cancel",
    ] {
        assert!(
            cx.debug_bounds(absent).is_none(),
            "did not expect selector {absent}"
        );
    }
}
