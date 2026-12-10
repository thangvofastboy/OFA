// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-gpui/src/sidebar/layout_tests/favorite_agents.rs.
// Changes: one host, starred through the window; the numbered order is checked against the paint.
use super::*;

fn listed(view: &Entity<HerdrWindow>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        view.read(cx)
            .sidebar_agents()
            .into_iter()
            .map(|(_, pane)| pane.to_owned())
            .collect()
    })
}

/// A starred agent is listed first under a Favorites heading, with a star
/// and a rule under it; the numbered order follows the paint; and with no
/// favorites the panel is as it was.
#[gpui::test]
fn a_favorite_is_listed_first_under_its_heading(cx: &mut gpui::TestAppContext) {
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
    let star = |pane: &str, favorite: bool, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            let found = view.update(cx, |view, cx| view.star_agent(0, pane, favorite, cx));
            full_draw(window, cx).clear(cx);
            found
        })
    };
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    let before = listed(&view, cx);
    assert_eq!(before, ["p0", "p1"]);
    assert!(cx.debug_bounds("header-Favorites").is_none());
    assert!(cx.debug_bounds("agent-favorites-rule").is_none());

    assert!(star("p1", true, cx));
    assert!(
        !star("p9", true, cx),
        "a pane without an agent is no favorite"
    );
    assert_eq!(listed(&view, cx), ["p1", "p0"]);
    let heading = cx.debug_bounds("header-Favorites").unwrap();
    let first = cx.debug_bounds("row-agent-p1").unwrap();
    let rule = cx.debug_bounds("agent-favorites-rule").unwrap();
    let second = cx.debug_bounds("row-agent-p0").unwrap();
    assert!(heading.bottom() <= first.top(), "{heading:?} {first:?}");
    assert!(first.bottom() <= rule.top() && rule.bottom() <= second.top());
    let mark = cx.debug_bounds("agent-star-local-p1").unwrap();
    let column = cx.debug_bounds("column-agent-p1").unwrap();
    assert!(first.contains(&mark.center()), "the star sits on its row");
    assert!(
        column.right() <= mark.left(),
        "the text ends before the star"
    );
    assert!(cx.debug_bounds("agent-star-local-p0").is_none());

    assert!(star("p1", false, cx));
    assert_eq!(listed(&view, cx), before);
    assert!(cx.debug_bounds("header-Favorites").is_none());
    assert!(cx.debug_bounds("agent-star-local-p1").is_none());

    assert!(star("p1", true, cx));
    view.update(cx, |view, _| {
        let mut gone = snapshot(6);
        gone.agents.retain(|agent| agent.pane_id != "p1");
        view.live.snapshot = Some(Arc::new(gone));
    });
    assert!(
        star("p1", false, cx),
        "an exited agent's star can be removed"
    );
    assert!(!star("p1", false, cx), "and only while it is starred");
}
