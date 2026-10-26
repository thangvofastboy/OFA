use super::*;
use crate::menu::workspace_close::CloseCheck;

#[gpui::test]
fn force_close_skips_a_pending_check_and_sends_the_close(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.live.status = crate::state::ConnectionStatus::Connected;
            let snapshot = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            snapshot.workspaces = sidebar::layout_tests::snapshot(7).workspaces;
            view.open_workspace_menu("w3", Default::default(), window, cx);
            view.menu.page = Some(super::super::Page::Dialog(WorkspaceAction::Close));
            let snapshot = view.live.snapshot.as_ref().unwrap();
            let target = view.menu.target.as_ref().unwrap();
            view.menu.close_check = Some(CloseCheck::fixture(snapshot, target, None));
        });
        window.draw(cx).clear(cx);
    });
    let force = cx.debug_bounds("dialog-force-close").unwrap();
    cx.simulate_click(force.center(), Default::default());
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let check = view.menu.close_check.as_ref().unwrap();
            assert!(check.ready(), "forcing finishes the check");
            assert!(check.report.as_ref().is_some_and(|report| report.unknown));
            // The close went out and reached the absent fixture connection.
            assert!(view.menu.error.is_some());
        })
    });
}

#[gpui::test]
fn force_close_is_gone_once_the_check_finishes(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.live.status = crate::state::ConnectionStatus::Connected;
            let snapshot = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            snapshot.workspaces = sidebar::layout_tests::snapshot(7).workspaces;
            view.open_workspace_menu("w3", Default::default(), window, cx);
            view.menu.page = Some(super::super::Page::Dialog(WorkspaceAction::Close));
            let snapshot = view.live.snapshot.as_ref().unwrap();
            let target = view.menu.target.as_ref().unwrap();
            let mut check = CloseCheck::fixture(snapshot, target, None);
            check.force();
            view.menu.close_check = Some(check);
        });
        window.draw(cx).clear(cx);
    });
    assert!(cx.debug_bounds("dialog-force-close").is_none());
    assert!(cx.debug_bounds("dialog-submit").is_some());
}
