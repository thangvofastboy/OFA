use super::*;
use crate::window::peer_drawer::status::confirm_for_merge;

fn sample_pr(allow_merge: bool, mergeable: bool) -> PeerPr {
    PeerPr {
        allow_merge,
        base: "develop".into(),
        checks: vec![source::PeerPrCheck {
            name: "ci".into(),
            outcome: "passed".into(),
        }],
        head: "feat/peer".into(),
        head_oid: "0123456789abcdef0123456789abcdef01234567".into(),
        merge_block: None,
        merge_methods: vec!["squash".into(), "rebase".into()],
        mergeable,
        number: 42,
        state: "OPEN".into(),
        title: "Remote peer".into(),
    }
}

#[test]
fn pr_merge_confirm_names_host_pr_short_sha_and_method() {
    let pr = sample_pr(true, true);
    let confirm = confirm_for_merge("dev\nbox", &pr, "squash");
    assert!(!confirm.detail.chars().any(char::is_control));
    assert!(confirm.detail.contains("#42"));
    assert!(confirm.detail.contains("Squash and merge"));
    assert!(confirm.detail.contains("Remote peer"));
    assert!(confirm.detail.contains("feat/peer"));
    assert!(confirm.detail.contains("develop"));
    assert!(confirm.detail.contains("01234567"));
    assert_eq!(
        confirm.action,
        ConfirmKind::PrMerge {
            head_oid: pr.head_oid,
            method: "squash".into(),
        }
    );
}

#[gpui::test]
fn status_panel_gates_merge_buttons_on_allow_merge_and_mergeable(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(1000.), px(700.)));
    view.update(cx, |this, cx| {
        let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
        drawer.section = PeerSection::Status;
        let (serial, _) = drawer.begin_fetch();
        drawer.apply_status(
            serial,
            Ok((
                Some(PeerHealth {
                    cores: Some(8),
                    cpu: Some(12.5),
                    disk_available: 10_000,
                    disk_percent: Some(50.0),
                    disk_total: 20_000,
                    load: Some([1.0, 0.5, 0.25]),
                    memory_percent: Some(40.0),
                    memory_total: 16_000,
                    memory_used: 6_400,
                    uptime_secs: Some(7_200),
                }),
                PeerOverview {
                    device: "Alpha".into(),
                    login_waiting: true,
                    phone_cleanup: "confirm_on_phone".into(),
                    usage: vec![source::PeerUsageRow {
                        plan: "pro".into(),
                        provider: "claude".into(),
                        used_percent: Some(33.0),
                        window_title: "5h".into(),
                    }],
                },
                Some(sample_pr(true, true)),
            )),
        );
        this.peer_drawer = Some(drawer);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));

    for selector in [
        "peer-status-panel",
        "peer-status-login-waiting",
        "peer-status-health",
        "peer-status-usage",
        "peer-status-pr",
        "peer-pr-merge-squash",
        "peer-pr-merge-rebase",
    ] {
        assert!(
            cx.debug_bounds(selector).is_some(),
            "missing selector {selector}"
        );
    }
    assert!(cx.debug_bounds("peer-pr-merge-merge").is_none());

    // Disable allow_merge -> no merge buttons rendered.
    view.update(cx, |this, cx| {
        if let Some(drawer) = &mut this.peer_drawer {
            drawer.snapshot.pr = Some(sample_pr(false, true));
        }
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("peer-pr-merge-squash").is_none());
    assert!(cx.debug_bounds("peer-pr-merge-rebase").is_none());
}
