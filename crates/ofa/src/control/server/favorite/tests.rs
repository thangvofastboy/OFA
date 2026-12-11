#![allow(clippy::unwrap_used)]
use super::*;
use crate::sidebar::layout_tests::{fixture_window, snapshot};
use gpui::TestAppContext;
use std::sync::Arc;

fn code(response: &Response) -> Option<ErrorCode> {
    match response {
        Response::Error { code, .. } => Some(*code),
        _ => None,
    }
}

fn caller(pane: Option<&str>) -> Caller {
    Caller {
        pane_id: pane.map(str::to_owned),
        ..Caller::default()
    }
}

/// `on` stars the caller's pane, `status` lists it, `off` unstars it, and a
/// pane without an agent or no pane at all is refused.
#[gpui::test]
fn favorite_stars_lists_and_unstars_the_callers_agent(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.snapshot = Some(Arc::new(snapshot(2)));
        view
    });
    let ask = |op: FavoriteOp, caller: Caller, cx: &mut gpui::VisualTestContext| {
        view.update(cx, |view, cx| answer(view, &caller, op, cx))
    };
    let set = |favorite| FavoriteOp::Set {
        favorite,
        pane: None,
    };

    assert_eq!(
        ask(set(true), caller(Some("p1")), cx),
        Response::Favorite {
            reply: Reply::Changed {
                favorite: true,
                pane: "p1".into(),
            },
        }
    );
    assert_eq!(
        ask(FavoriteOp::Status {}, caller(None), cx),
        Response::Favorite {
            reply: Reply::Status {
                panes: vec!["p1".into()],
            },
        }
    );
    let other = FavoriteOp::Set {
        favorite: true,
        pane: Some("p9".into()),
    };
    assert_eq!(
        code(&ask(other, caller(Some("p1")), cx)),
        Some(ErrorCode::NotFound)
    );
    assert_eq!(
        code(&ask(set(true), caller(None), cx)),
        Some(ErrorCode::InvalidRequest)
    );
    assert!(matches!(
        ask(set(false), caller(Some("p1")), cx),
        Response::Favorite {
            reply: Reply::Changed {
                favorite: false,
                ..
            },
        }
    ));
    assert_eq!(
        ask(FavoriteOp::Status {}, caller(None), cx),
        Response::Favorite {
            reply: Reply::Status { panes: Vec::new() },
        }
    );
}

#[gpui::test]
fn a_caller_of_another_session_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.snapshot = Some(Arc::new(snapshot(2)));
        view
    });
    let caller = Caller {
        daemon_socket: Some("/nonexistent/other-session.sock".into()),
        ..caller(Some("p1"))
    };
    let response = view.update(cx, |view, cx| {
        answer(view, &caller, FavoriteOp::Status {}, cx)
    });
    assert_eq!(code(&response), Some(ErrorCode::WorkspaceNotFound));
}
