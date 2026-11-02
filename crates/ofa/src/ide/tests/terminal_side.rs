//! `[code] terminal` puts IDE mode's terminal below, above, left or right of
//! the code, and the tree's button moves it to the next side.
use super::*;
use crate::config::TerminalSide;

#[gpui::test]
fn the_terminal_sits_on_the_chosen_side_of_the_code(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, &dir.path().join("src"));
    draw(cx);
    toggle(&view, cx);
    for side in TerminalSide::ALL {
        view.update(cx, |view, cx| {
            view.config.code.terminal = *side;
            cx.notify();
        });
        draw(cx);
        let code = cx.debug_bounds("group").unwrap();
        let terminal = cx.debug_bounds("g1-group").unwrap();
        let divider = cx.debug_bounds("group-divider-0").unwrap();
        match side {
            TerminalSide::Bottom => assert!(terminal.top() >= code.bottom(), "{side:?}"),
            TerminalSide::Top => assert!(terminal.bottom() <= code.top(), "{side:?}"),
            TerminalSide::Right => assert!(terminal.left() >= code.right(), "{side:?}"),
            TerminalSide::Left => assert!(terminal.right() <= code.left(), "{side:?}"),
        }
        assert_eq!(
            divider.size.width > divider.size.height,
            side.stacked(),
            "{side:?}: the divider lies between them"
        );
    }
}

#[test]
fn the_button_steps_through_every_side() {
    let mut side = TerminalSide::default();
    let mut seen = Vec::new();
    for _ in TerminalSide::ALL {
        seen.push(side);
        side = side.next();
    }
    assert_eq!(side, TerminalSide::default());
    assert_eq!(seen, TerminalSide::ALL);
}
