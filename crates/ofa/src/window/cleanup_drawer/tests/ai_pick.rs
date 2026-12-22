use super::*;

#[gpui::test]
fn hero_ai_pick_and_clear_update_selection_without_blocking_ui(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);

    assert!(cx.debug_bounds("cleanup-hero").is_some());
    assert!(cx.debug_bounds("cleanup-ai-pick").is_some());
    assert!(cx.debug_bounds("cleanup-clear-ticks").is_some());
    assert!(cx.debug_bounds("cleanup-rescan").is_some());

    // Initially offered() ticks at least one safe item; Clear empties ticks.
    assert!(!ticked_labels(&view, cx).is_empty());
    click_on(cx, "cleanup-clear-ticks");
    assert!(ticked_labels(&view, cx).is_empty());

    // Clicking AI Auto-Select runs off UI thread (falling back to safe rules when
    // assistant is disabled) and populates cleanup-ai-banner + ticks.
    click_on(cx, "cleanup-ai-pick");
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            matches!(
                view.cleanup_drawer
                    .as_ref()
                    .and_then(|d| d.ai_pick.as_ref()),
                Some(AiPickState::Done(_))
            )
        })
    });
    draw(cx);
    assert!(!ticked_labels(&view, cx).is_empty());
    assert!(cx.debug_bounds("cleanup-ai-banner").is_some());
    assert!(cx.debug_bounds("cleanup-ai-dismiss").is_some());

    click_on(cx, "cleanup-ai-dismiss");
    assert!(cx.debug_bounds("cleanup-ai-banner").is_none());
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn confirm_dialog_toggles_remember_polkit_for_system_items(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report
        .system
        .found
        .push(cleanup::SystemEntry::AptCache(CacheSize::Exact(4 << 20)));

    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.seed_cleanup_report(&report, &[]);
            let Some(CleanupDrawer {
                scan: Scan::Done(listing),
                ..
            }) = &mut view.cleanup_drawer
            else {
                panic!("no listing");
            };
            listing.toggle(0);
            view.ask_cleanup_removal(cx);
        })
    });
    // The drawer slides in by the real clock; click once it has stopped.
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    assert!(cx.debug_bounds("cleanup-remember-polkit").is_some());
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().remember_polkit
    }));

    click_on(cx, "cleanup-remember-polkit");
    assert!(!view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().remember_polkit
    }));
}
