//! The drawer draws as its own cached view: terminal output reuses it, and a
//! change made through the window redraws it. These draw without `refresh`,
//! which would bypass every cache.
use super::*;

fn plain_draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn renders(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| view.read(cx).peer_view.read(cx).renders)
}

#[gpui::test]
fn terminal_output_reuses_the_drawer_and_a_change_redraws_it(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(1000.), px(700.)));
    view.update(cx, |this, cx| {
        this.peer_drawer = Some(PeerDrawer::new(vec![peer("a", "Alpha")], None));
        cx.notify();
    });
    plain_draw(cx);
    let drawn = renders(&view, cx);
    assert!(drawn > 0);

    cx.update(|_, cx| view.update(cx, |view, cx| view.redraw_terminal(cx)));
    plain_draw(cx);
    assert_eq!(renders(&view, cx), drawn);

    // A change made through the window reaches the drawer's view.
    view.update(cx, |this, cx| {
        if let Some(drawer) = &mut this.peer_drawer {
            drawer.section = PeerSection::Tasks;
        }
        cx.notify();
    });
    plain_draw(cx);
    assert_eq!(renders(&view, cx), drawn + 1);
    assert!(cx.debug_bounds("peer-tasks-panel").is_some());
}
