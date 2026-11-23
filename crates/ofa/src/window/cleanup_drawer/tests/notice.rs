//! Why a removal did not start is told through the scan that follows it,
//! and not carried into every later scan.
use super::*;
use crate::cleanup::{Outcome, Selection};
use removal::Wire;
use std::sync::mpsc;

fn noticed(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .is_some_and(|drawer| drawer.notice.is_some())
    })
}

#[gpui::test]
fn a_notice_outlives_the_scan_that_follows_but_not_the_next(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    // The removal slot is held, so the second removal cannot start.
    let (release, wait) = mpsc::channel::<()>();
    let run = move |_: Selection, _: &Job<'_, _>| {
        let _ = wait.recv();
        Outcome::default()
    };
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_removal(&REMOVAL, Selection::default(), run, Wire::LIVE, window, cx);
            view.start_cleanup_removal(
                &REMOVAL,
                Selection::default(),
                |_, _| Outcome::default(),
                Wire::LIVE,
                window,
                cx,
            );
        })
    });
    assert!(noticed(&view, cx));

    open_offered(&view, &SLOT, cx);
    assert!(noticed(&view, cx));
    assert!(cx.debug_bounds("cleanup-notice").is_some());

    open_offered(&view, &SLOT, cx);
    assert!(!noticed(&view, cx));
    assert!(cx.debug_bounds("cleanup-notice").is_none());
    let _ = release.send(());
}
