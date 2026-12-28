//! The header's parts sit at the window's edges, also when a terminal on the
//! left reverses the row of groups.
use super::*;
use crate::config::TerminalSide;

#[gpui::test]
fn the_header_s_ends_follow_the_drawn_order_of_the_groups(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, &dir.path().join("src"));
    view.update(cx, |view, _| view.toggle_sidebar());
    draw(cx);
    toggle(&view, cx);
    for side in [TerminalSide::Right, TerminalSide::Left] {
        view.update(cx, |view, cx| {
            view.config.code.terminal = side;
            cx.notify();
        });
        draw(cx);
        let code = cx.debug_bounds("group").unwrap();
        let terminal = cx.debug_bounds("g1-group").unwrap();
        let (left, right) = if code.left() < terminal.left() {
            (code, terminal)
        } else {
            (terminal, code)
        };
        let leading = cx.debug_bounds("strip-titlebar-leading").unwrap();
        let trailing = cx.debug_bounds("strip-titlebar-trailing").unwrap();
        assert!(
            left.contains(&leading.center()),
            "{side:?}: {leading:?} {left:?}"
        );
        assert!(
            right.contains(&trailing.center()),
            "{side:?}: {trailing:?} {right:?}"
        );
    }
}
