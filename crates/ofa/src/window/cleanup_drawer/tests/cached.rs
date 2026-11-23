//! The drawer draws as its own cached view: its animation frames redraw it
//! alone, and terminal output does not redraw it at all. These draw without
//! `refresh`, which would bypass every cache.
use super::*;
use std::{cell::Cell, rc::Rc};

/// A report of `count` dangling images, and nothing else.
fn images(count: usize) -> Report {
    report(local_docker(DockerItems {
        images: (0..count)
            .map(|index| fixtures::Image {
                id: format!("sha256:{index:012}"),
                size: Some(1 << 20),
            })
            .collect(),
        ..DockerItems::default()
    }))
}

fn plain_draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// How often the drawer and the sidebar rendered.
fn renders(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> (usize, usize) {
    cx.update(|_, cx| {
        let window = view.read(cx);
        (
            window.cleanup_view.read(cx).renders,
            window.sidebar_view.read(cx).renders,
        )
    })
}

/// Counts the notifications of `view`.
fn notifications(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
) -> (Rc<Cell<usize>>, Subscription) {
    let count = Rc::new(Cell::new(0));
    let counter = count.clone();
    let subscription =
        cx.update(|_, cx| cx.observe(view, move |_, _| counter.set(counter.get() + 1)));
    (count, subscription)
}

#[gpui::test]
fn a_removal_frame_redraws_the_drawer_but_not_the_window_or_sidebar(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.seed_cleanup_removing(&images(3));
            cx.notify();
        })
    });
    plain_draw(cx);
    let (notified, _subscription) = notifications(&view, cx);
    let (drawer, sidebar) = renders(&view, cx);
    assert!(drawer > 0);

    // The spinner asked for the next frame, which notifies only the drawer.
    let ran = cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(ran > 0, "the spinner asked for no frame");
    plain_draw(cx);
    assert_eq!(renders(&view, cx), (drawer + 1, sidebar));
    assert_eq!(notified.get(), 0);
}

#[gpui::test]
fn terminal_output_reuses_the_drawer_and_a_tick_redraws_it(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let scanned = offered();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.seed_cleanup_report(&scanned.report, &scanned.open);
            cx.notify();
        })
    });
    plain_draw(cx);
    let (drawer, _) = renders(&view, cx);

    cx.update(|_, cx| view.update(cx, |view, cx| view.redraw_terminal(cx)));
    plain_draw(cx);
    assert_eq!(renders(&view, cx).0, drawer);

    // A change made through the window reaches the drawer's view.
    let volume = view.read_with(cx, |view, _| {
        item_of(
            view.cleanup_drawer.as_ref().unwrap().listing().unwrap(),
            "Volume pgdata",
        )
    });
    cx.update(|_, cx| view.update(cx, |view, cx| view.toggle_cleanup_item(volume, cx)));
    plain_draw(cx);
    assert_eq!(renders(&view, cx).0, drawer + 1);
}

#[test]
fn a_group_draws_every_line_unless_a_removal_runs() {
    let report = images(rows::LOCKED_LINES + 20);
    let groups = rows::groups(&report, &[]);
    let docker = only(&groups, rows::Kind::Docker);
    let (all, none) = docker.shown(false);
    assert_eq!((all.len(), none), (docker.lines.len(), 0));
    let (some, rest) = docker.shown(true);
    assert_eq!((some.len(), rest), (rows::LOCKED_LINES, 20));
    assert_eq!(some, &docker.lines[..rows::LOCKED_LINES]);
}

#[gpui::test]
fn a_removal_draws_a_long_group_cut_short(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.seed_cleanup_removing(&images(rows::LOCKED_LINES + 20));
            cx.notify();
        })
    });
    draw(cx);
    assert!(cx.debug_bounds("cleanup-check-0").is_some());
    assert!(
        cx.debug_bounds(Box::leak(
            format!("cleanup-check-{}", rows::LOCKED_LINES).into_boxed_str()
        ))
        .is_none()
    );
    assert!(cx.debug_bounds("cleanup-group-docker-more").is_some());
}

#[gpui::test]
fn a_reused_drawer_still_takes_clicks_and_escape(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    // Drawn from the cache, not rendered again.
    plain_draw(cx);
    let (drawer, _) = renders(&view, cx);
    plain_draw(cx);
    assert_eq!(renders(&view, cx).0, drawer);

    let volume = view.read_with(cx, |view, _| {
        item_of(
            view.cleanup_drawer.as_ref().unwrap().listing().unwrap(),
            "Volume pgdata",
        )
    });
    let selector = Box::leak(format!("cleanup-check-{volume}").into_boxed_str());
    click_on(cx, selector);
    assert!(ticked_labels(&view, cx).contains(&"Volume pgdata".to_owned()));

    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));
}
