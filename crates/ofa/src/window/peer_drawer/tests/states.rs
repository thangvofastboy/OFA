use super::*;

fn status_ok() -> peer::Result<FetchedStatus> {
    Ok((
        Some(PeerHealth {
            cpu: Some(15.0),
            ..PeerHealth::default()
        }),
        PeerOverview::default(),
        None,
    ))
}

#[test]
fn a_failed_refresh_keeps_the_data_and_marks_it_stale() {
    let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
    let (serial, _) = drawer.begin_fetch();
    drawer.apply_status(serial, Err(peer::Error::Locked));
    assert!(!drawer.loaded.contains(&PeerSection::Status));
    assert!(!drawer.stale);
    assert!(drawer.error.is_some());

    let (serial, _) = drawer.begin_fetch();
    drawer.apply_status(serial, status_ok());
    assert!(drawer.loaded.contains(&PeerSection::Status));
    assert!(!drawer.stale && drawer.error.is_none());

    let (serial, _) = drawer.begin_fetch();
    drawer.apply_status(serial, Err(peer::Error::Locked));
    assert!(drawer.stale);
    assert!(drawer.snapshot.health.is_some());

    // A cancelled fetch changes nothing shown.
    let (serial, _) = drawer.begin_fetch();
    drawer.apply_status(serial, Err(peer::Error::Cancelled));
    assert!(drawer.stale);
}

fn draw_tasks(
    cx: &mut TestAppContext,
    setup: impl FnOnce(&mut PeerDrawer),
) -> &mut VisualTestContext {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(1000.), px(700.)));
    view.update(cx, |this, cx| {
        let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
        drawer.section = PeerSection::Tasks;
        setup(&mut drawer);
        this.peer_drawer = Some(drawer);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    cx
}

#[gpui::test]
fn no_empty_state_shows_while_loading_or_after_a_failed_first_fetch(cx: &mut TestAppContext) {
    let cx = draw_tasks(cx, |drawer| {
        let _ = drawer.begin_fetch();
    });
    assert!(cx.debug_bounds("peer-drawer-loading").is_some());
    assert!(cx.debug_bounds("peer-tasks-empty").is_none());
}

#[gpui::test]
fn a_failed_first_fetch_says_nothing_loaded(cx: &mut TestAppContext) {
    let cx = draw_tasks(cx, |drawer| {
        let (serial, _) = drawer.begin_fetch();
        drawer.apply_tasks(serial, Err(peer::Error::Locked));
    });
    assert!(cx.debug_bounds("peer-drawer-error").is_some());
    assert!(cx.debug_bounds("peer-drawer-unloaded").is_some());
    assert!(cx.debug_bounds("peer-tasks-empty").is_none());
}

#[gpui::test]
fn a_failed_refresh_shows_the_old_data_as_stale(cx: &mut TestAppContext) {
    let cx = draw_tasks(cx, |drawer| {
        let (serial, _) = drawer.begin_fetch();
        drawer.apply_tasks(serial, Ok(PeerTasksView::default()));
        let (serial, _) = drawer.begin_fetch();
        drawer.apply_tasks(serial, Err(peer::Error::Locked));
    });
    assert!(cx.debug_bounds("peer-drawer-stale").is_some());
    assert!(cx.debug_bounds("peer-tasks-empty").is_some());
}
