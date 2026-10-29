//! The process monitor opens as a drawer down the left side, from the
//! status bar's first icon, and its headers sort and its parents fold.
use super::*;

fn open(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::bind_keys(cx);
        crate::sidebar::layout_tests::fixture_window(window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    (view, cx)
}

fn tick(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.poll_app_processes(cx));
        crate::sidebar::layout_tests::full_draw(window, cx).clear(cx);
    })
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"))
        .center();
    cx.simulate_click(at, Modifiers::default());
}

#[gpui::test]
fn the_drawer_runs_down_the_left_and_sorts_and_folds(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let (watch, updates, _commands) = Watch::fake();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.show_app_processes(watch, window, cx));
    });
    // The app (10), a server (20) and its child (21), and a tool (30).
    updates
        .send(listing(&[(10, 0), (20, 1), (21, 2), (30, 1)]))
        .unwrap();
    tick(&view, cx);
    // The slide-in runs on the clock; once it is over the drawer stays put.
    std::thread::sleep(std::time::Duration::from_millis(300));
    tick(&view, cx);
    let viewport = cx.update(|window, _| window.viewport_size());
    let drawer = cx.debug_bounds("app-processes").unwrap();
    assert!(drawer.left().abs() <= px(1.), "against the left edge");
    assert!(drawer.size.width <= viewport.width * 0.7 + px(1.));
    assert!(
        drawer.size.height >= viewport.height - px(2.),
        "full height"
    );

    // Folding the server hides its child; unfolding brings it back.
    assert!(cx.debug_bounds("app-process-2").is_some());
    click(cx, "app-process-fold-1");
    tick(&view, cx);
    assert!(cx.debug_bounds("app-process-2").is_none());
    click(cx, "app-process-fold-1");
    tick(&view, cx);
    assert!(cx.debug_bounds("app-process-2").is_some());

    // Sorting by pid, then flipped, puts the tool above the server.
    click(cx, "app-processes-sort-pid");
    tick(&view, cx);
    click(cx, "app-processes-sort-pid");
    tick(&view, cx);
    let server = cx.debug_bounds("app-process-1").unwrap();
    let tool = cx.debug_bounds("app-process-3").unwrap();
    assert!(tool.top() < server.top());

    click(cx, "app-processes-close");
    tick(&view, cx);
    view.read_with(cx, |v, _| assert!(v.menu.page.is_none()));
}

#[gpui::test]
fn the_status_bar_opens_the_process_monitor(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    let button = cx.debug_bounds("status-processes").unwrap();
    let bar = cx.debug_bounds("connection-status").unwrap();
    assert!(
        button.left() - bar.left() < px(40.),
        "at the bar's left end"
    );
    cx.simulate_click(button.center(), Modifiers::default());
    view.read_with(cx, |v, _| assert_eq!(v.menu.page, Some(Page::AppProcesses)));
}
