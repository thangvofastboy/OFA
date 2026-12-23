//! Rows under every Claude agent, drawn headless: the per-agent limit, the
//! "all" setting, the reveal, and the collapsed summary row with its own
//! click.
use super::sub_agent_rows::{hold_each, job, rows, window};
use crate::claude_session::activity::State;
use gpui::{Entity, Modifiers, VisualTestContext};

fn running(count: usize) -> Vec<crate::claude_session::activity::Job> {
    (0..count)
        .map(|i| job(&format!("job {i}"), State::Running, None))
        .collect()
}

/// `p1`'s rows, as `rows` counts `p0`'s.
fn other_rows(cx: &mut VisualTestContext) -> usize {
    [
        "sub-agent-p1-0",
        "sub-agent-p1-1",
        "sub-agent-p1-2",
        "sub-agent-p1-3",
        "sub-agent-p1-4",
    ]
    .into_iter()
    .filter(|selector| cx.debug_bounds(selector).is_some())
    .count()
}

fn set(
    view: &Entity<crate::HerdrWindow>,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut crate::HerdrWindow),
) {
    cx.update(|_, cx| view.update(cx, |view, _| change(view)));
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.refresh();
        crate::sidebar::layout_tests::full_draw(window, cx).clear(cx);
    });
}

#[gpui::test]
fn every_agent_gets_rows_the_others_two(cx: &mut gpui::TestAppContext) {
    for devices in [false, true] {
        let (view, cx) = window(cx, devices);
        let label = if devices { "devices" } else { "panel" };
        set(&view, cx, |view| view.config.show_sub_agents_all = true);
        hold_each(&view, cx, vec![("p0", running(5)), ("p1", running(5))]);
        assert_eq!(rows(cx), 4, "{label}");
        assert!(cx.debug_bounds("sub-agents-more-p0").is_some(), "{label}");
        assert_eq!(other_rows(cx), 2, "{label}");
        assert!(cx.debug_bounds("sub-agents-more-p1").is_some(), "{label}");
        // Each agent's rows sit right under it.
        let agent = cx.debug_bounds("agent-local-p1").unwrap();
        let row = cx.debug_bounds("sub-agent-p1-0").unwrap();
        assert_eq!(row.top(), agent.bottom(), "{label}");
        // The other host's agents get none.
        let remote = cx.debug_bounds("agent-ssh:test-p0").unwrap();
        let remote_next = cx.debug_bounds("agent-ssh:test-p1").unwrap();
        assert_eq!(remote_next.top(), remote.bottom(), "{label}");

        // "All" off: the focused agent's rows only.
        set(&view, cx, |view| view.config.show_sub_agents_all = false);
        hold_each(&view, cx, vec![("p0", running(5)), ("p1", running(5))]);
        assert_eq!(rows(cx), 4, "{label}");
        assert_eq!(other_rows(cx), 0, "{label}");
    }
}

#[gpui::test]
fn the_reveal_follows_the_focused_agent_below_another_agents_rows(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx, false);
    set(&view, cx, |view| {
        view.endpoints.truncate(1);
        view.config.show_sub_agents_all = true;
        // `p1`, below `p0`, takes the focus.
        let snapshot = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
        snapshot.agents[0].focused = false;
        snapshot.agents[1].focused = true;
        snapshot.focused_pane_id = Some("p1".into());
    });
    hold_each(&view, cx, Vec::new());
    let revealed = cx.update(|_, cx| view.read(cx).sidebar_revealed[1].get());
    assert!(revealed.is_some());
    // This machine alone: the agent's mark has one selector.
    let bare = cx.debug_bounds("mark-agent-p1").unwrap();
    cx.update(|_, cx| view.read(cx).sidebar_revealed[1].set(None));
    hold_each(&view, cx, vec![("p0", running(3)), ("p1", running(1))]);
    assert_eq!(
        cx.update(|_, cx| view.read(cx).sidebar_revealed[1].get()),
        revealed
    );
    // `p0`'s rows push the focused agent down by their height.
    let first = cx.debug_bounds("sub-agent-p0-0").unwrap();
    let last = cx.debug_bounds("sub-agents-more-p0").unwrap();
    let mark = cx.debug_bounds("mark-agent-p1").unwrap();
    assert_eq!(mark.top() - bare.top(), last.bottom() - first.top());
    assert_eq!(mark.size, bare.size);
    assert!(cx.debug_bounds("sub-agent-p1-0").is_some());
}

#[gpui::test]
fn collapsed_rows_open_and_close_from_their_summary(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx, false);
    set(&view, cx, |view| {
        view.config.show_sub_agents_all = true;
        view.config.show_sub_agents_expanded = false;
    });
    hold_each(&view, cx, Vec::new());
    let bare = cx.debug_bounds("agent-local-p0").unwrap();
    let neighbour_height = cx.debug_bounds("agent-local-p1").unwrap().size.height;
    hold_each(&view, cx, vec![("p0", running(5)), ("p1", running(3))]);
    assert_eq!((rows(cx), other_rows(cx)), (0, 0));
    let toggle = cx.debug_bounds("sub-agents-toggle-p0").unwrap();
    assert!(cx.debug_bounds("sub-agents-toggle-p1").is_some());
    assert!(cx.debug_bounds("sub-agents-more-p0").is_none());
    let agent = cx.debug_bounds("agent-local-p0").unwrap();
    assert_eq!(agent, bare);
    assert_eq!(agent.size.height, neighbour_height);
    assert_eq!(toggle.top(), agent.bottom());

    // Open: the rows follow the summary, with the same limit. The summary
    // only toggles: it does not navigate.
    cx.simulate_click(toggle.center(), Modifiers::default());
    draw(cx);
    assert!(cx.update(|_, cx| view.read(cx).pending_navigation.is_none()));
    assert_eq!((rows(cx), other_rows(cx)), (4, 0));
    let first = cx.debug_bounds("sub-agent-p0-0").unwrap();
    assert_eq!(first.top(), toggle.bottom());
    assert_eq!(cx.debug_bounds("agent-local-p0").unwrap(), bare);
    let other = cx.debug_bounds("sub-agents-toggle-p1").unwrap();
    cx.simulate_click(other.center(), Modifiers::default());
    draw(cx);
    assert_eq!(other_rows(cx), 2);

    // Closed again.
    let toggle = cx.debug_bounds("sub-agents-toggle-p0").unwrap();
    cx.simulate_click(toggle.center(), Modifiers::default());
    draw(cx);
    assert_eq!((rows(cx), other_rows(cx)), (0, 2));

    // The agent's own row navigates and does not toggle.
    let agent = cx.debug_bounds("agent-local-p1").unwrap();
    cx.simulate_click(agent.center(), Modifiers::default());
    draw(cx);
    assert_eq!(other_rows(cx), 2);
    assert!(cx.update(|_, cx| view.read(cx).sub_agents.open.contains("p1")));
    assert!(cx.update(|_, cx| view.read(cx).pending_navigation.is_some()));

    // No listed jobs: no summary.
    hold_each(
        &view,
        cx,
        vec![("p0", vec![job("old", State::Done, Some(11 * 60))])],
    );
    assert!(cx.debug_bounds("sub-agents-toggle-p0").is_none());
}
