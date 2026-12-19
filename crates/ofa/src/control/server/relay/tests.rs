#![allow(clippy::unwrap_used)]
use super::*;
use crate::control::protocol::relay::MAX_CLIENT_NAME;
use crate::sidebar::layout_tests::fixture_window;
use gpui::TestAppContext;

fn mcp(client: Option<&str>) -> Via {
    Via::Mcp {
        client: client.map(str::to_owned),
    }
}

fn code(response: Option<Response>) -> Option<ErrorCode> {
    match response {
        Some(Response::Error { code, .. }) => Some(code),
        _ => None,
    }
}

/// Without a window the app cannot see the switch, so it stays off.
#[gpui::test]
fn without_a_window_a_relayed_request_is_refused(cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert_eq!(code(refusal(&mcp(None), cx)), Some(ErrorCode::NoWindow));
    });
}

/// `[features] mcp` decides, off by default, and a client name the app
/// could not show is refused whatever the switch says.
#[gpui::test]
fn the_mcp_switch_decides_and_bad_names_are_refused(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    let named = mcp(Some("Claude Code"));
    // App-level, as the server runs: a window being updated cannot be read.
    cx.cx.update(|cx| {
        assert_eq!(code(refusal(&named, cx)), Some(ErrorCode::Unsupported));
    });
    view.update(cx, |view, _| view.config.features.mcp = true);
    let long = "x".repeat(MAX_CLIENT_NAME + 1);
    cx.cx.update(|cx| {
        assert_eq!(refusal(&named, cx), None);
        assert_eq!(refusal(&mcp(None), cx), None);
        for bad in ["", "bad\u{1b}[2Jname", long.as_str()] {
            assert_eq!(
                code(refusal(&mcp(Some(bad)), cx)),
                Some(ErrorCode::InvalidRequest),
                "{bad:?}"
            );
        }
    });
}

/// A dialog a client opened says so; a direct request or a refused one
/// shows nothing.
#[gpui::test]
fn a_dialog_opened_for_a_client_names_it(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    let relayed = Caller {
        via: Some(mcp(Some("Cursor"))),
        ..Caller::default()
    };
    view.update(cx, |view, cx| {
        announce(view, &Caller::default(), &Response::done("opened"), cx);
        assert!(view.flash.is_none());
        let refused = Response::error(ErrorCode::Failed, "no");
        announce(view, &relayed, &refused, cx);
        assert!(view.flash.is_none());
        announce(view, &relayed, &Response::done("opened"), cx);
        let (flash, _) = view.flash.as_ref().unwrap();
        assert!(flash.text.contains("Cursor"), "{}", flash.text);
    });
}
