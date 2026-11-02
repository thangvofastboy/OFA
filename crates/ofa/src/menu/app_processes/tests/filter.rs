//! Typing filters the drawer's tree, Escape clears the filter before it
//! closes the drawer, each row graphs its CPU, and the sort outlives a close.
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

#[gpui::test]
fn typing_narrows_the_tree_and_escape_clears_it_first(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let (watch, updates, _commands) = Watch::fake();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.show_app_processes(watch, window, cx));
    });
    updates
        .send(listing(&[(10, 0), (20, 1), (21, 2), (30, 1)]))
        .unwrap();
    updates
        .send(listing(&[(10, 0), (20, 1), (21, 2), (30, 1)]))
        .unwrap();
    tick(&view, cx);
    assert!(cx.debug_bounds("app-process-graph-3").is_some());

    cx.simulate_keystrokes("2 1");
    tick(&view, cx);
    view.read_with(cx, |v, _| assert_eq!(v.app_process_filter(), Some("21")));
    // proc21 and the parents above it stay; the tool goes.
    for kept in ["app-process-0", "app-process-1", "app-process-2"] {
        assert!(cx.debug_bounds(kept).is_some(), "{kept}");
    }
    assert!(cx.debug_bounds("app-process-3").is_none());

    cx.simulate_keystrokes("backspace backspace x y z");
    tick(&view, cx);
    assert!(cx.debug_bounds("app-processes-no-match").is_some());

    cx.simulate_keystrokes("escape");
    tick(&view, cx);
    view.read_with(cx, |v, _| {
        assert_eq!(v.app_process_filter(), Some(""));
        assert!(v.menu.page.is_some(), "the first Escape only clears");
    });
    assert!(cx.debug_bounds("app-process-3").is_some());
    cx.simulate_keystrokes("escape");
    tick(&view, cx);
    view.read_with(cx, |v, _| assert!(v.menu.page.is_none()));
}

#[gpui::test]
fn the_sort_and_folds_are_there_when_it_opens_again(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let (watch, updates, _commands) = Watch::fake();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.show_app_processes(watch, window, cx));
    });
    updates.send(listing(&[(10, 0), (20, 1), (21, 2)])).unwrap();
    tick(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.sort_app_processes(Column::Memory, cx);
            v.fold_app_process(
                Identity {
                    pid: 20,
                    started: 1,
                },
                cx,
            );
        })
    });
    cx.simulate_keystrokes("escape");
    tick(&view, cx);

    let (watch, _updates, _commands) = Watch::fake();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.show_app_processes(watch, window, cx));
    });
    view.read_with(cx, |v, _| {
        let processes = v.menu.app_processes.as_ref().unwrap();
        assert_eq!(processes.view.sort.column, Column::Memory);
        assert!(processes.view.collapsed.contains(&Identity {
            pid: 20,
            started: 1
        }));
        assert!(processes.filter.is_empty(), "a filter is not kept");
    });
}
