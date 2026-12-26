use super::*;
use crate::agents_grid::refresh::Preview;
use crate::browser::{Location, Shown, Store};
use herdr_client::protocol::AgentStatus;

fn grid_tabs(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| {
        let scope = crate::browser::scope(&view.read(cx).endpoints[0]);
        cx.try_global::<Store>().map_or(0, |store| {
            store
                .in_workspace(&scope, "w0")
                .filter(|tab| tab.location == Some(Location::Agents))
                .count()
        })
    })
}

fn primary_shows(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Shown {
    cx.update(|_, cx| {
        let view = view.read(cx);
        let group = view.primary_group().unwrap();
        view.group_shown(group, cx)
    })
}

fn order(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext, id: TabId) -> Vec<TileKey> {
    view.read_with(cx, |view, _| {
        view.agents_grid.pages[&id].order.keys().to_vec()
    })
}

#[gpui::test]
fn the_command_opens_one_grid_tab_with_a_tile_per_listed_agent(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    draw(cx);
    assert!(cx.debug_bounds("agents-tab").is_none());

    open(&view, cx);
    assert_eq!(grid_tabs(&view, cx), 1);
    poll(&view, cx, false);
    draw(cx);
    let tab = cx.debug_bounds("agents-tab").unwrap();
    for tile in ["agents-tile-local-p0", "agents-tile-local-p1"] {
        let bounds = cx.debug_bounds(tile).unwrap_or_else(|| panic!("{tile}"));
        assert!(tab.contains(&bounds.origin), "{tile} lies in the tab");
    }
    // The fixture's socket has no API beside it: status only.
    let id = page_id(&view, cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.agents_grid.tiles.len(), 2);
        assert_eq!(view.agents_grid.pages[&id].order.keys().len(), 2);
    });

    open(&view, cx);
    assert_eq!(grid_tabs(&view, cx), 1, "brought back, not opened again");
}

#[gpui::test]
fn a_tile_on_a_host_without_previews_says_why(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    poll(&view, cx, false);
    draw(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let batch = view.grid_batch(true, cx);
            assert!(batch.is_none(), "nothing to read on this host");
        })
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.agents_grid.tiles.len(), 2);
        for tile in view.agents_grid.tiles.values() {
            assert_eq!(tile.preview, Preview::Unavailable);
        }
    });
    // Nothing is asked while the app is behind others.
    cx.update(|_, cx| view.update(cx, |view, cx| assert!(view.grid_batch(false, cx).is_none())));
}

#[gpui::test]
fn clicking_a_tile_opens_its_agent_and_the_shortcut_comes_back(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(460.)));
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    draw(cx);
    assert_eq!(primary_shows(&view, cx), Shown::Page(id));
    // Scrolled a little, the first tile still whole on screen.
    let scroll = view.read_with(cx, |view, _| view.agents_grid.pages[&id].scroll.clone());
    assert!(
        scroll.max_offset().y > gpui::px(20.),
        "{:?}",
        scroll.max_offset()
    );
    scroll.set_offset(gpui::point(gpui::px(0.), gpui::px(-20.)));
    draw(cx);

    // p0 runs in tab t0, which the daemon already focuses: the grid must
    // still give way to it.
    let tile = cx.debug_bounds("agents-tile-local-p0").unwrap();
    cx.simulate_click(tile.center(), gpui::Modifiers::default());
    draw(cx);
    assert_eq!(primary_shows(&view, cx), Shown::Terminal);
    view.read_with(cx, |view, _| {
        // The fixture has no connection to send it on yet, so it waits.
        assert_eq!(
            view.pending_navigation,
            Some(crate::navigation::NavigationTarget::Pane("p0".into()))
        );
        assert_eq!(view.agents_grid.origin, Some(id));
        assert_eq!(
            view.agents_grid.pages[&id].selected,
            Some(key("local", "p0"))
        );
    });
    poll(&view, cx, true);
    assert!(
        !view.read_with(cx, |view, _| view.grid_job_running()),
        "no grid on screen"
    );

    let before = scroll.offset();
    assert_eq!(before.y, gpui::px(-20.));
    run(&view, cx, Command::AgentsGrid);
    poll(&view, cx, false);
    draw(cx);
    assert_eq!(primary_shows(&view, cx), Shown::Page(id));
    assert_eq!(scroll.offset(), before, "scrolled where it was");
    view.read_with(cx, |view, _| {
        assert_eq!(view.agents_grid.origin, None, "the way back is used once");
        assert_eq!(
            view.agents_grid.pages[&id].selected,
            Some(key("local", "p0"))
        );
    });
    cx.update(|window, cx| {
        let view = view.read(cx);
        assert!(view.agents_grid.pages[&id].focus.is_focused(window));
    });
}

#[gpui::test]
fn the_order_holds_while_shown_and_follows_the_sidebar_when_shown_again(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    assert_eq!(
        order(&view, cx, id),
        [key("local", "p0"), key("local", "p1")]
    );

    // p1 needs the user and a new blocked agent joins: the sidebar lists
    // them first, the grid on screen does not move its tiles.
    edit_snapshot(&view, cx, |snapshot| {
        snapshot.agents[1].agent_status = AgentStatus::Blocked;
        snapshot.agents[1].state_change_seq = 5;
        let mut new = snapshot.agents[0].clone();
        new.pane_id = "p2".into();
        new.agent_status = AgentStatus::Blocked;
        new.state_change_seq = 6;
        snapshot.agents.insert(0, new);
    });
    poll(&view, cx, false);
    let held = order(&view, cx, id);
    assert_eq!(
        held,
        [key("local", "p0"), key("local", "p1"), key("local", "p2")]
    );
    let listed: Vec<TileKey> = view.read_with(cx, |view, _| {
        view.grid_agents()
            .into_iter()
            .map(|(_, agent, _)| key("local", &agent.pane_id))
            .collect()
    });
    assert_ne!(listed, held, "the sidebar's own order moved");

    // Hidden behind the agent's tab, then shown again.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let group = view.primary_group().unwrap();
            view.choose_herdr_tab(group, "t0", window, cx);
        })
    });
    poll(&view, cx, false);
    assert_eq!(order(&view, cx, id), held);
    cx.update(|window, cx| view.update(cx, |view, cx| view.show_browser_tab(id, window, cx)));
    poll(&view, cx, false);
    assert_eq!(order(&view, cx, id), listed);
}

#[gpui::test]
fn the_refresh_job_runs_only_while_a_grid_is_on_screen_and_in_front(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let running = |view: &Entity<HerdrWindow>, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| view.grid_job_running())
    };
    poll(&view, cx, true);
    assert!(running(&view, cx));
    poll(&view, cx, false);
    assert!(!running(&view, cx), "the app went behind others");
    poll(&view, cx, true);
    assert!(running(&view, cx));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let group = view.primary_group().unwrap();
            view.choose_herdr_tab(group, "t0", window, cx);
        })
    });
    poll(&view, cx, true);
    assert!(!running(&view, cx), "hidden behind a terminal");

    let id = page_id(&view, cx);
    cx.update(|_, cx| Store::update(cx, |store| store.close(id)));
    poll(&view, cx, true);
    view.read_with(cx, |view, _| {
        assert!(view.agents_grid.pages.is_empty());
        assert!(view.agents_grid.tiles.is_empty());
        assert!(!view.grid_job_running());
    });
}

#[gpui::test]
fn an_agent_in_another_workspace_is_navigated_to(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    draw(cx);
    let tile = cx.debug_bounds("agents-tile-local-p1").unwrap();
    cx.simulate_click(tile.center(), gpui::Modifiers::default());
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.pending_navigation,
            Some(crate::navigation::NavigationTarget::Pane("p1".into()))
        );
        assert_eq!(view.agents_grid.origin, Some(id));
        assert_eq!(
            view.agents_grid.pages[&id].selected,
            Some(key("local", "p1"))
        );
    });
    // Its tab is chosen by the reveal once the daemon arrives in w1; until
    // then the grid stays where it is.
    assert_eq!(primary_shows(&view, cx), Shown::Page(id));
}

#[gpui::test]
fn the_way_back_from_another_workspace_lands_on_the_grid(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    draw(cx);
    let tile = cx.debug_bounds("agents-tile-local-p1").unwrap();
    cx.simulate_click(tile.center(), gpui::Modifiers::default());
    // The daemon arrives in p1's workspace, w1.
    edit_snapshot(&view, cx, |snapshot| {
        snapshot.focused_workspace_id = Some("w1".into());
    });
    poll(&view, cx, false);
    draw(cx);

    run(&view, cx, Command::AgentsGrid);
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.agents_grid.focus_when_shown.map(|(tab, _)| tab),
            Some(id)
        );
        assert_eq!(
            view.pending_navigation,
            Some(crate::navigation::NavigationTarget::Workspace("w0".into()))
        );
    });
    // Back in w0, the grid is drawn and takes the keyboard.
    edit_snapshot(&view, cx, |snapshot| {
        snapshot.focused_workspace_id = Some("w0".into());
    });
    poll(&view, cx, false);
    draw(cx);
    assert_eq!(primary_shows(&view, cx), Shown::Page(id));
    view.read_with(cx, |view, _| {
        assert!(view.agents_grid.focus_when_shown.is_none())
    });
    cx.update(|window, cx| {
        assert!(
            view.read(cx).agents_grid.pages[&id]
                .focus
                .is_focused(window)
        );
    });
    // Used once: the command now opens the focused workspace's grid.
    view.read_with(cx, |view, _| assert_eq!(view.agents_grid.origin, None));
}

#[gpui::test]
fn the_way_back_pressed_before_the_daemon_leaves_still_returns(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    draw(cx);
    let tile = cx.debug_bounds("agents-tile-local-p1").unwrap();
    cx.simulate_click(tile.center(), gpui::Modifiers::default());
    // The snapshot still shows w0; the move to p1 in w1 is on its way.
    run(&view, cx, Command::AgentsGrid);
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.pending_navigation,
            Some(crate::navigation::NavigationTarget::Workspace("w0".into())),
            "the way back replaces the move still waiting"
        );
        assert_eq!(view.agents_grid.origin, None);
    });
    assert_eq!(primary_shows(&view, cx), Shown::Page(id));
}
