use super::*;
use std::sync::Arc;

fn open(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| view.claude_drawer.is_some())
}

#[gpui::test]
fn the_strip_item_opens_the_drawer_refusing_another_computer(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    draw(cx);
    assert!(cx.debug_bounds(Item::Claude.id()).is_some());

    click_item(&view, Item::Claude, cx);
    draw(cx);
    view.read_with(cx, |view, _| {
        let drawer = view.claude_drawer.as_ref().unwrap();
        assert!(matches!(drawer.session, Shown::NotLocal));
        // Nothing is read for a window of another computer.
        assert!(drawer._task.is_none());
    });
    assert!(cx.debug_bounds("claude-drawer").is_some());
    assert!(cx.debug_bounds("claude-drawer-context").is_none());

    click_item(&view, Item::Claude, cx);
    draw(cx);
    assert!(!open(&view, cx));
    assert!(cx.debug_bounds("claude-drawer").is_none());
}

#[gpui::test]
fn only_one_drawer_is_open_at_a_time(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click_item(&view, Item::Cleanup, cx);
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_some()));

    click_item(&view, Item::Claude, cx);
    view.read_with(cx, |view, _| {
        assert!(view.cleanup_drawer.is_none());
        assert!(view.claude_drawer.is_some());
    });

    click_item(&view, Item::Cleanup, cx);
    view.read_with(cx, |view, _| {
        assert!(view.cleanup_drawer.is_some());
        assert!(view.claude_drawer.is_none());
    });
}

#[gpui::test]
fn opening_an_open_drawer_leaves_it_as_it_is(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let first =
        cx.update(|window, cx| view.update(cx, |view, cx| view.open_claude_drawer(window, cx)));
    assert_eq!(first, Opened::NotLocal);
    let again =
        cx.update(|window, cx| view.update(cx, |view, cx| view.open_claude_drawer(window, cx)));
    assert_eq!(again, Opened::AlreadyOpen);
    assert!(open(&view, cx));
}

#[gpui::test]
fn escape_closes_it_and_the_close_button_is_big_enough(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click_item(&view, Item::Claude, cx);
    draw(cx);
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!open(&view, cx));

    click_item(&view, Item::Claude, cx);
    draw(cx);
    let close = cx.debug_bounds("claude-drawer-close").unwrap();
    assert!(close.size.width >= px(32.) && close.size.height >= px(32.));
}

#[gpui::test]
fn a_pane_without_claude_says_so(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    show(&view, resolved(target("p1"), Err(NoSession::NotClaude)), cx);
    assert!(cx.debug_bounds("claude-drawer-no-session").is_some());
    assert!(cx.debug_bounds("claude-drawer-environment").is_some());
    assert!(cx.debug_bounds("claude-drawer-context").is_none());
    assert!(cx.debug_bounds("claude-drawer-changes").is_some());
}

#[gpui::test]
fn a_session_draws_from_what_was_applied(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    show(
        &view,
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        cx,
    );
    for selector in [
        "claude-drawer-environment",
        "claude-drawer-used",
        "claude-drawer-share",
        "claude-drawer-row",
        "claude-drawer-connector",
        "claude-drawer-refresh",
        "claude-drawer-changes",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    // Drawing again changes nothing the drawer holds: no read ran.
    draw(cx);
    view.read_with(cx, |view, _| {
        let drawer = view.claude_drawer.as_ref().unwrap();
        assert!(drawer.reading.is_none());
        assert!(drawer._task.is_none());
        assert_eq!(drawer.context.as_ref().unwrap().used, 136_500);
    });
}

#[gpui::test]
fn the_drawer_follows_the_focused_pane(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    show(
        &view,
        resolved(target("elsewhere"), Ok(gathered("/t/a.jsonl", false))),
        cx,
    );
    // No snapshot yet: nothing to follow, so the drawer stays.
    let moved = cx.update(|_, cx| view.update(cx, |view, _| view.follow_focused_pane()));
    assert!(!moved);
    // The snapshot's focused pane is not `elsewhere`: it starts over on it.
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.live.snapshot = Some(Arc::new(ask::snapshot()));
            assert!(view.follow_focused_pane());
        })
    });
    view.read_with(cx, |view, _| {
        let drawer = view.claude_drawer.as_ref().unwrap();
        assert_eq!(drawer.target.as_ref().unwrap().pane_id, "w1:p1");
        assert!(drawer.context.is_none());
        assert!(matches!(drawer.session, Shown::Loading));
    });
}

#[gpui::test]
fn refresh_is_for_the_pane_focused_now(cx: &mut TestAppContext) {
    fn never(_: Place<'_>) -> Result<String, crate::extensions::Error> {
        panic!("claude mcp list ran for the pane left")
    }
    let (view, cx) = drawer_window(cx);
    show(
        &view,
        resolved(target("elsewhere"), Ok(gathered("/t/a.jsonl", false))),
        cx,
    );
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.claude_drawer.as_mut().unwrap().runner = never;
            view.live.snapshot = Some(Arc::new(ask::snapshot()));
            view.refresh_claude_drawer(cx);
            let drawer = view.claude_drawer.as_ref().unwrap();
            assert_eq!(drawer.target.as_ref().unwrap().pane_id, "w1:p1");
            assert!(!view.claude_mcp_running());
        })
    });
    cx.run_until_parked();
}

#[gpui::test]
fn an_unknown_profile_says_its_estimates_are_the_projects_only(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    show(
        &view,
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", true))),
        cx,
    );
    assert!(cx.debug_bounds("claude-drawer-project-only").is_some());
    show(
        &view,
        resolved(target("p1"), Ok(gathered("/t/b.jsonl", false))),
        cx,
    );
    assert!(cx.debug_bounds("claude-drawer-project-only").is_none());
}
