//! The drawer's command chips open the palette on one plugin's commands,
//! for the pane the drawer shows.
use super::*;
use crate::claude_commands::Group;
use render::SLIDE;

/// Gives the window the mock daemon's snapshot: pane `w1:p1`, focused.
fn with_panes(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> crate::window::MockPeer {
    let peer = crate::window::MockPeer::new();
    cx.update(|_, cx| view.update(cx, |view, cx| peer.prepare(view, cx)));
    peer
}

/// Opens the `/mods` commands while the drawer shows `pane`, which need
/// not be the focused one.
fn open_for(view: &Entity<HerdrWindow>, pane: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.claude_drawer = Some(drawer_on(pane));
            view.open_claude_group(Group::Mods, window, cx);
        })
    });
}

fn open_mods(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    // The drawer slides in by the real clock: let it finish, as the Clean
    // up drawer's tests do, so the click lands on the chip.
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    let chip = cx.debug_bounds("claude-drawer-commands-1").unwrap();
    cx.simulate_click(chip.center(), Modifiers::default());
    // `palette::tests::claude_groups` checks the filter and query it opens on.
    view.read_with(cx, |view, _| {
        assert_eq!(view.menu.page, Some(crate::menu::Page::Palette));
        let shown = view
            .claude_drawer
            .as_ref()
            .and_then(|drawer| drawer.target.as_ref())
            .map(|target| target.pane_id.as_str());
        let (pane, error) = view.menu.palette.as_ref().unwrap().claude_target();
        assert_eq!(pane, shown);
        assert_eq!(error, None);
    });
}

#[gpui::test]
fn a_session_lists_the_command_groups(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let _peer = with_panes(&view, cx);
    show(
        &view,
        resolved(target("w1:p1"), Ok(gathered("/t/a.jsonl", false))),
        cx,
    );
    assert!(cx.debug_bounds("claude-drawer-commands").is_some());
    open_mods(&view, cx);
}

#[gpui::test]
fn another_computer_still_lists_the_command_groups(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.claude_drawer = Some(ClaudeDrawer::new(Shown::NotLocal));
            cx.notify();
        })
    });
    draw(cx);
    open_mods(&view, cx);
}

#[gpui::test]
fn no_session_lists_no_commands(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    show(&view, resolved(target("p1"), Err(NoSession::NotClaude)), cx);
    assert!(cx.debug_bounds("claude-drawer-commands").is_none());
}

#[gpui::test]
fn a_drawer_behind_the_focus_keeps_its_own_pane(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let _peer = with_panes(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let snapshot = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            let mut other = snapshot.panes[0].clone();
            other.pane_id = "w1:p2".into();
            other.focused = false;
            snapshot.panes.push(other);
        })
    });
    // The focus is on `w1:p1`; the drawer has not followed it yet.
    open_for(&view, "w1:p2", cx);
    view.read_with(cx, |view, _| {
        let (pane, error) = view.menu.palette.as_ref().unwrap().claude_target();
        assert_eq!((pane, error), (Some("w1:p2"), None));
    });
}

#[gpui::test]
fn a_drawer_on_a_closed_pane_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    let _peer = with_panes(&view, cx);
    open_for(&view, "w1:gone", cx);
    view.read_with(cx, |view, _| {
        let (pane, error) = view.menu.palette.as_ref().unwrap().claude_target();
        assert_eq!(pane, None);
        assert_eq!(error, Some("The pane the Claude drawer shows is gone"));
    });
}
