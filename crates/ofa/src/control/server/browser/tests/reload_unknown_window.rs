//! `browser reload --window` naming no open window says so, rather than
//! that the pane has no tabs.
use super::*;
use crate::sidebar::layout_tests::fixture_window;

#[gpui::test]
fn reloading_in_a_window_that_is_not_there_is_not_found(cx: &mut gpui::TestAppContext) {
    let (view, window_cx) = cx.add_window_view(fixture_window);
    let (id, daemon) = window_cx.update(|window, cx| {
        let id = window.window_handle().window_id().as_u64();
        let socket = view.read_with(cx, |view, _| {
            view.endpoints[view.selected_endpoint]
                .connection
                .target
                .socket_path()
                .unwrap()
        });
        (id, socket.to_str().unwrap().to_owned())
    });
    cx.update(|cx| {
        let caller = Caller {
            pane_id: Some("w_1:p1".into()),
            daemon_socket: Some(daemon),
            window: Some(id + 1000),
            ..Caller::default()
        };
        let Response::Error { code, message } = reload(&caller, cx) else {
            panic!("an unknown window was answered as reloaded");
        };
        assert_eq!(code, ErrorCode::NotFound);
        assert_eq!(message, format!("OFA has no window {}", id + 1000));
    });
}
