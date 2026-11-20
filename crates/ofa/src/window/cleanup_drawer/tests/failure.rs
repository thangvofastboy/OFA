use super::*;

#[gpui::test]
fn the_close_button_is_at_least_32px(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.toggle_cleanup_drawer(window, cx)));
    draw(cx);
    let bounds = cx.debug_bounds("cleanup-drawer-close").unwrap();
    assert!(bounds.size.width >= px(32.) && bounds.size.height >= px(32.));
}

#[gpui::test]
fn a_failed_scan_offers_scan_again(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(&SLOT, |_| Err(cleanup::Error::Cancelled), window, cx);
        })
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            matches!(
                view.cleanup_drawer.as_ref().map(|d| &d.scan),
                Some(Scan::Failed(_))
            )
        })
    });
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    assert!(cx.debug_bounds("cleanup-failure").is_some());
    click_on(cx, "cleanup-scan-again");
    draw(cx);
    // The fixture is not the local session, so the new scan ends in NotLocal,
    // which has nothing to retry.
    assert!(cx.debug_bounds("cleanup-failure").is_some());
    assert!(cx.debug_bounds("cleanup-scan-again").is_none());
}

#[gpui::test]
fn the_wrong_session_has_no_scan_again(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.toggle_cleanup_drawer(window, cx)));
    draw(cx);
    assert!(cx.debug_bounds("cleanup-failure").is_some());
    assert!(cx.debug_bounds("cleanup-scan-again").is_none());
}
