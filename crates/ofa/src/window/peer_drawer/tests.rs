use super::*;
use crate::{
    remote::peer::{
        source::{PeerCleanupItem, PeerCleanupScan, PeerTask, PeerTaskLimits, TaskAction},
        store::{PairedWith, Token},
    },
    sidebar::layout_tests::{fixture_window, full_draw},
};
use core::prelude::v1::test;
use std::num::NonZeroU16;

mod cached;
mod claude;
mod cleanup;
mod display;
mod states;
mod status;
mod tasks;
mod write;

fn peer(host: &str, name: &str) -> Peer {
    Peer {
        device_id: format!("dev-{host}"),
        host: host.into(),
        name: name.into(),
        paired: 1_700_000_000,
        paired_with: PairedWith::ScreenCode,
        peer_port: NonZeroU16::new(7777).unwrap(),
        server_key: "00".repeat(32),
        token: Token::new("token-value".into()),
    }
}

#[test]
fn selecting_peer_or_section_cancels_prior_fetch_and_resets_confirm() {
    let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha"), peer("b", "Beta")], None);
    assert_eq!(drawer.selected_host.as_deref(), Some("a"));
    assert_eq!(drawer.section, PeerSection::Status);

    let (gen1, cancel1) = drawer.begin_fetch();
    drawer.request_confirm(PendingConfirm::new(
        "a",
        "Cancel task",
        "cancel task-1",
        ConfirmKind::TaskAction(TaskAction::Cancel { id: 1 }),
    ));
    assert!(drawer.pending_confirm.is_some());
    assert!(!cancel1.load(Ordering::Acquire));

    assert!(drawer.select_peer("b".into()));
    assert!(cancel1.load(Ordering::Acquire));
    assert_eq!(drawer.selected_host.as_deref(), Some("b"));
    assert!(drawer.pending_confirm.is_none());
    assert!(drawer.snapshot.health.is_none());

    // Stale response from gen1 is ignored.
    drawer.apply_status(
        gen1,
        Ok((
            Some(PeerHealth {
                cpu: Some(15.0),
                ..PeerHealth::default()
            }),
            PeerOverview::default(),
            None,
        )),
    );
    assert!(drawer.snapshot.health.is_none());

    let (gen2, cancel2) = drawer.begin_fetch();
    assert!(drawer.select_section(PeerSection::Tasks));
    assert!(cancel2.load(Ordering::Acquire));
    assert_eq!(drawer.section, PeerSection::Tasks);
    drawer.apply_tasks(
        gen2,
        Ok(PeerTasksView {
            tasks: vec![PeerTask {
                id: 9,
                ..PeerTask::default()
            }],
            ..PeerTasksView::default()
        }),
    );
    assert!(drawer.snapshot.tasks.tasks.is_empty());

    // Selecting unknown peer or same section is a no-op.
    assert!(!drawer.select_peer("missing".into()));
    assert!(!drawer.select_section(PeerSection::Tasks));
}

#[test]
fn pending_confirm_sanitizes_control_chars_and_bounds_text() {
    let long = "x".repeat(source::MAX_CONFIRM * 2);
    let confirm = PendingConfirm::new(
        "dev\nbox\x1b[31m",
        "Delete\titems\r\nnow",
        &format!("rm\x00{long}"),
        ConfirmKind::CleanupRemove {
            ids: vec![1],
            scan: PeerCleanupScan {
                id: 1,
                window: "10".into(),
            },
        },
    );
    assert!(!confirm.host.chars().any(char::is_control));
    assert!(!confirm.title.chars().any(char::is_control));
    assert!(!confirm.detail.chars().any(char::is_control));
    assert!(confirm.detail.chars().count() <= source::MAX_CONFIRM);
    assert!(confirm.detail.starts_with(&confirm.host));

    let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
    drawer.request_confirm(confirm);
    drawer.cancel_confirm();
    assert!(drawer.pending_confirm.is_none());
}

#[test]
fn set_peers_preserves_valid_selection_and_drops_removed_peer() {
    let mut drawer = PeerDrawer::new(
        vec![peer("a", "Alpha"), peer("b", "Beta")],
        Some("b".into()),
    );
    drawer.snapshot.tasks.tasks.push(PeerTask {
        id: 1,
        ..PeerTask::default()
    });
    drawer.set_peers(vec![peer("b", "Beta"), peer("c", "Gamma")], None);
    assert_eq!(drawer.selected_host.as_deref(), Some("b"));
    assert_eq!(drawer.snapshot.tasks.tasks.len(), 1);

    drawer.set_peers(vec![peer("c", "Gamma")], None);
    assert_eq!(drawer.selected_host.as_deref(), Some("c"));
    assert!(drawer.snapshot.tasks.tasks.is_empty());
}

#[gpui::test]
fn drawer_renders_prepared_state_and_confirm_modal(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(1000.), px(700.)));
    view.update(cx, |this, cx| {
        let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha"), peer("b", "Beta")], None);
        drawer.snapshot.health = Some(PeerHealth {
            cpu: Some(12.5),
            cores: Some(8),
            ..PeerHealth::default()
        });
        drawer.request_confirm(PendingConfirm::new(
            "a",
            "Merge PR #7",
            "merge pull request 7 (squash)",
            ConfirmKind::PrMerge {
                head_oid: "0123456789abcdef0123456789abcdef01234567".into(),
                method: "squash".into(),
            },
        ));
        this.peer_drawer = Some(drawer);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));

    let selectors = [
        "peer-drawer",
        "peer-drawer-picker",
        "peer-drawer-sections",
        "peer-section-status",
        "peer-section-tasks",
        "peer-section-cleanup",
        "peer-section-claude",
        "peer-status-panel",
        "peer-drawer-confirm",
        "peer-drawer-confirm-detail",
    ];
    for selector in selectors {
        assert!(
            cx.debug_bounds(selector).is_some(),
            "missing debug selector {selector}"
        );
    }
}
