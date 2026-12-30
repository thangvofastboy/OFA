use super::*;

fn running(drawer: &mut PeerDrawer) {
    drawer.write = Some(RunningWrite {
        host: "a".into(),
        title: "Cancel task #1".into(),
    });
}

#[test]
fn a_running_write_survives_fetches_and_holds_the_other_actions() {
    let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha"), peer("b", "Beta")], None);
    running(&mut drawer);

    // A refresh or a cancelled fetch is not the write.
    let _ = drawer.begin_fetch();
    drawer.cancel_in_flight();
    assert!(drawer.writing());

    assert!(!drawer.select_peer("b".into()));
    assert!(!drawer.select_section(PeerSection::Tasks));
    assert_eq!(drawer.selected_host.as_deref(), Some("a"));
    assert_eq!(drawer.section, PeerSection::Status);

    drawer.request_confirm(PendingConfirm::new(
        "a",
        "Retry",
        "retry",
        ConfirmKind::TaskAction(TaskAction::Retry { id: 1 }),
    ));
    assert!(drawer.pending_confirm.is_none());
    assert_eq!(
        drawer.write_text().as_deref(),
        Some("Running on a: Cancel task #1…")
    );
}

#[test]
fn a_write_outcome_stays_until_another_peer_is_picked() {
    let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha"), peer("b", "Beta")], None);
    drawer.write_outcome = Some(WriteOutcome::Done("Done on a: Retry".into()));
    let (serial, _) = drawer.begin_fetch();
    drawer.apply_tasks(serial, Err(peer::Error::Locked));
    assert!(drawer.select_section(PeerSection::Tasks));
    assert!(drawer.write_outcome.is_some());
    assert!(drawer.select_peer("b".into()));
    assert!(drawer.write_outcome.is_none());
}

#[gpui::test]
fn the_drawer_shows_a_running_write_and_dims_its_actions(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(1000.), px(700.)));
    view.update(cx, |this, cx| {
        let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
        running(&mut drawer);
        this.peer_drawer = Some(drawer);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("peer-drawer-write").is_some());

    // Refresh is refused while the write runs: no fetch starts.
    view.update(cx, |this, cx| this.refresh_peer_drawer(cx));
    view.read_with(cx, |this, _| {
        assert!(!this.peer_drawer.as_ref().unwrap().loading);
    });
}
