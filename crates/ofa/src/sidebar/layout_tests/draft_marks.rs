// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-gpui/src/sidebar/layout_tests/drafted_agents.rs.
// Changes: the draft comes from the app's store through the window tick; no unread dot or second host.
use super::*;
use crate::chat::drafts::{Drafts, Place, Seen};

/// An agent whose chat holds a draft not sent has a pencil at its row's end,
/// and its text ends before it; another agent has none, and sending the
/// draft takes the pencil away.
#[gpui::test]
fn a_drafted_agent_has_a_pencil_clear_of_its_text(cx: &mut gpui::TestAppContext) {
    let (fixture, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let mut view = fixture_window(window, cx);
            view.live.snapshot = Some(Arc::new(snapshot(6)));
            view
        });
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        SidebarFixture(view)
    });
    let view = cx.update(|_, cx| fixture.read(cx).0.clone());
    cx.simulate_resize(size(px(800.), px(600.)));
    cx.run_until_parked();
    let draft = |text: &str, seen: Seen, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            let endpoint = view.read(cx).endpoints[0].id.clone();
            let seen = Drafts::record(cx, &Place::new(&endpoint, "p1", "session"), text, seen);
            view.update(cx, |view, cx| view.poll_chats(window, cx));
            full_draw(window, cx).clear(cx);
            seen
        })
    };

    let seen = draft("unsent", None, cx);
    let row = cx.debug_bounds("row-agent-p1").unwrap();
    let pencil = cx.debug_bounds("agent-drafted-local-p1").unwrap();
    let column = cx.debug_bounds("column-agent-p1").unwrap();
    assert!(row.contains(&pencil.center()), "the pencil sits on its row");
    assert!(
        column.right() <= pencil.left(),
        "the text ends before the pencil: {column:?} {pencil:?}"
    );
    assert!(cx.debug_bounds("agent-drafted-local-p0").is_none());

    draft("", seen, cx);
    assert!(cx.debug_bounds("agent-drafted-local-p1").is_none());
}
