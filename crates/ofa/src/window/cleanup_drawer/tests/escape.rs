use super::*;
use crate::cleanup::{Outcome, RemoveProgress, Selection};
use removal::Wire;
use std::sync::mpsc;

fn press_escape(_: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("escape");
    draw(cx);
}

fn open(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| view.shown_cleanup_drawer().is_some())
}

#[gpui::test]
fn escape_closes_the_drawer(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    press_escape(&view, cx);
    assert!(!open(&view, cx));
    assert!(cx.debug_bounds("cleanup-drawer").is_none());
}

#[gpui::test]
fn escape_cancels_the_confirmation_before_closing(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    click_on(cx, "cleanup-delete");
    draw(cx);
    assert!(cx.debug_bounds("cleanup-confirm").is_some());

    press_escape(&view, cx);
    assert!(open(&view, cx));
    assert!(cx.debug_bounds("cleanup-confirm").is_none());
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().removal.is_none()
    }));

    press_escape(&view, cx);
    assert!(!open(&view, cx));
}

#[gpui::test]
fn escape_hides_a_removal_that_goes_on(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let (release, hold) = mpsc::channel::<()>();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_removal(
                &REMOVAL,
                Selection::default(),
                move |_, _: &Job<'_, Option<RemoveProgress>>| {
                    let _ = hold.recv();
                    Outcome::default()
                },
                Wire::LIVE,
                window,
                cx,
            );
        })
    });
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().removal.is_some()
    }));

    press_escape(&view, cx);
    assert!(!open(&view, cx));
    assert!(cx.debug_bounds("cleanup-drawer").is_none());
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer.as_ref().unwrap().removal.is_some()
    }));
    // The keyboard is the window's again, not a handle nothing draws.
    assert!(cx.update(|window, cx| view.read(cx).focus.is_focused(window)));

    release.send(()).unwrap();
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer.as_ref().unwrap().removal.is_none()
        })
    });
    // Settled while hidden: no scan follows, and the drawer stays hidden.
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(matches!(drawer.scan, Scan::Done(_)));
        assert!(drawer.stale);
        assert!(!drawer.visible);
    });
}

#[gpui::test]
fn clicking_the_drawer_takes_the_keyboard_back(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    cx.update(|window, cx| view.update(cx, |view, cx| window.focus(&view.focus, cx)));
    click_on(cx, "cleanup-drawer");
    press_escape(&view, cx);
    assert!(!open(&view, cx));
}
