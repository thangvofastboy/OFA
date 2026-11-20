use super::*;
use crate::{browser::Store, sidebar::layout_tests::fixture_window};

fn page() -> Option<Location> {
    Some(Location::Web {
        url: WebUrl::try_from("https://a.test/").unwrap(),
    })
}

#[gpui::test]
fn reload_with_a_window_counts_only_that_windows_tabs(cx: &mut gpui::TestAppContext) {
    let (view, window_cx) = cx.add_window_view(fixture_window);
    let (id, scope, daemon, workspace) = window_cx.update(|window, cx| {
        let id = window.window_handle().window_id().as_u64();
        view.read_with(cx, |view, _| {
            let socket = view.endpoints[view.selected_endpoint]
                .connection
                .target
                .socket_path()
                .unwrap();
            let workspace = view.live.snapshot.as_ref().unwrap().workspaces[0]
                .workspace_id
                .clone();
            (
                id,
                Scope::local(&socket),
                socket.to_str().unwrap().to_owned(),
                workspace,
            )
        })
    });
    // Outside the window's own update, as the server runs it.
    cx.update(|cx| {
        let mut store = Store::default();
        let pane = Some("w_1:p1".to_owned());
        store
            .open(scope.clone(), &workspace, page(), pane.clone())
            .unwrap();
        // A workspace the window does not list.
        store
            .open(scope, "not-listed", page(), pane.clone())
            .unwrap();
        cx.set_global(store);
        let reload = |window, cx: &mut App| {
            reload(
                &Caller {
                    pane_id: pane.clone(),
                    daemon_socket: Some(daemon.clone()),
                    window,
                    ..Caller::default()
                },
                cx,
            )
        };
        assert_eq!(reload(None, cx), Response::Reloaded { tabs: 2 });
        assert_eq!(reload(Some(id), cx), Response::Reloaded { tabs: 1 });
        assert_eq!(
            reload(Some(id + 1000), cx),
            Response::Reloaded { tabs: 0 },
            "a window that is not there has none of the pages"
        );
    });
}
