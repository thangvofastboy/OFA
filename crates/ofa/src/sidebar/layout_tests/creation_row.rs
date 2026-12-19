use super::*;
use crate::menu::CreationPhase;

fn connected(window: &mut Window, cx: &mut Context<HerdrWindow>) -> HerdrWindow {
    let mut view = fixture_window(window, cx);
    view.live.snapshot = Some(Arc::new(snapshot(6)));
    view.live.status = crate::state::ConnectionStatus::Connected;
    view.live.supports_surface = true;
    view.endpoints[0].live = view.live.clone();
    view
}

/// A worktree being created reads on a line of its own under the workspace
/// it was asked from, and a refusal carries Retry and Dismiss.
#[gpui::test]
fn a_creation_reads_on_a_line_under_its_workspace(cx: &mut gpui::TestAppContext) {
    let (fixture, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| connected(window, cx));
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        SidebarFixture(view)
    });
    let view = cx.update(|_, cx| fixture.read(cx).0.clone());
    cx.simulate_resize(size(px(800.), px(700.)));
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    let child = cx.debug_bounds("row-sidebar-child").unwrap();
    assert!(cx.debug_bounds("creation-local-0").is_none());

    view.update(cx, |view, cx| {
        let snapshot = view.live.snapshot.clone().unwrap();
        let local = crate::endpoint::LOCAL;
        let waiting = CreationPhase::Creating;
        view.creations
            .fixture(local, &snapshot, 3, "worktree/brave-river", waiting);
        let refused = CreationPhase::Failed("worktree_create_failed: branch exists".into());
        view.creations
            .fixture(local, &snapshot, 3, "worktree/calm-lake", refused);
        cx.notify();
    });
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    let waiting = cx.debug_bounds("creation-local-0").unwrap();
    let failed = cx.debug_bounds("creation-local-1").unwrap();
    assert_eq!(failed.top(), waiting.bottom());
    // The rows after the workspace make room for both lines.
    let moved = cx.debug_bounds("row-sidebar-child").unwrap();
    assert!(failed.bottom() <= moved.top(), "{failed:?} {moved:?}");
    assert!(moved.top() > child.top());

    let retry = cx.debug_bounds("creation-retry-local-1").unwrap();
    let dismiss = cx.debug_bounds("creation-dismiss-local-1").unwrap();
    assert!(failed.contains(&retry.center()) && failed.contains(&dismiss.center()));
    assert!(retry.right() <= dismiss.left());
    // A creation still waiting offers neither.
    assert!(cx.debug_bounds("creation-retry-local-0").is_none());
    assert!(cx.debug_bounds("creation-dismiss-local-0").is_none());

    view.update(cx, |view, cx| view.dismiss_creation(1, cx));
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("creation-local-1").is_none());
    assert!(cx.debug_bounds("creation-local-0").is_some());
}
