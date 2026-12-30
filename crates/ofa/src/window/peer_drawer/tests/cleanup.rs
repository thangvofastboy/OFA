use super::*;
use crate::window::peer_drawer::cleanup::confirm_for_cleanup;

fn sample_cleanup(host: Option<&str>) -> PeerCleanup {
    PeerCleanup {
        host: host.map(str::to_owned),
        items: vec![
            PeerCleanupItem {
                bytes: 2048,
                group: "caches".into(),
                id: 0,
                name: "cargo\ntarget".into(),
                phone: true,
                ticked: true,
            },
            PeerCleanupItem {
                bytes: 4096,
                group: "system".into(),
                id: 1,
                name: "apt cache".into(),
                phone: false,
                ticked: true,
            },
        ],
        scan: Some(PeerCleanupScan {
            id: 5,
            window: "99".into(),
        }),
        setting: "confirm_on_phone".into(),
        state: "report".into(),
        total_bytes: 6144,
    }
}

#[test]
fn cleanup_selection_and_confirm_exclude_computer_only_and_ssh_hosts() {
    let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
    let (serial, _) = drawer.begin_fetch();
    drawer.apply_cleanup(serial, Ok(sample_cleanup(None)));
    assert_eq!(drawer.selected_cleanup_ids, [0].into_iter().collect());

    let cleanup = drawer.snapshot.cleanup.as_ref().unwrap();
    let confirm = confirm_for_cleanup(
        "dev\nbox",
        cleanup,
        cleanup.scan.clone().unwrap(),
        &[0, 1].into_iter().collect(),
    )
    .unwrap();
    assert!(!confirm.detail.chars().any(char::is_control));
    assert!(confirm.detail.contains("Remove 1 items"));
    assert!(confirm.detail.contains("cargo target"));
    assert!(confirm.danger());
    assert_eq!(
        confirm.action,
        ConfirmKind::CleanupRemove {
            ids: vec![0],
            scan: PeerCleanupScan {
                id: 5,
                window: "99".into(),
            },
        }
    );

    let ssh = sample_cleanup(Some("ssh-box"));
    assert!(
        confirm_for_cleanup(
            "dev",
            &ssh,
            ssh.scan.clone().unwrap(),
            &[0].into_iter().collect()
        )
        .is_none()
    );
}

#[gpui::test]
fn cleanup_panel_renders_scan_items_and_remove_button(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(1000.), px(700.)));
    view.update(cx, |this, cx| {
        let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
        drawer.section = PeerSection::Cleanup;
        let (serial, _) = drawer.begin_fetch();
        drawer.apply_cleanup(serial, Ok(sample_cleanup(None)));
        this.peer_drawer = Some(drawer);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));

    for selector in [
        "peer-cleanup-panel",
        "peer-cleanup-scan",
        "peer-cleanup-remove",
        "peer-cleanup-item-0",
        "peer-cleanup-item-1",
    ] {
        assert!(
            cx.debug_bounds(selector).is_some(),
            "missing selector {selector}"
        );
    }
}
