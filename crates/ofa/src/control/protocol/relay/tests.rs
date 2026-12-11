#![allow(clippy::unwrap_used)]
use super::*;
use crate::control::protocol::{Call, Caller, FeedbackRequest, favorite::FavoriteOp};

fn mcp(client: &str) -> Via {
    Via::Mcp {
        client: Some(client.into()),
    }
}

/// A relayed request carries `via`; a direct one leaves it off the wire, so
/// an older app still reads what a direct `ofa` sends.
#[test]
fn via_has_a_stable_wire_form_and_is_left_off_when_direct() {
    let mut status = Request::Status(Caller::default());
    assert_eq!(
        serde_json::to_string(&status).unwrap(),
        r#"{"method":"status","pane_id":null,"workspace_id":null,"daemon_socket":null}"#
    );
    status.set_via(Some(mcp("Claude Code")));
    let text = serde_json::to_string(&status).unwrap();
    assert_eq!(
        text,
        r#"{"method":"status","pane_id":null,"workspace_id":null,"daemon_socket":null,"via":{"mcp":{"client":"Claude Code"}}}"#
    );
    assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), status);
    let unnamed: Request = serde_json::from_str(r#"{"method":"status","via":{"mcp":{}}}"#).unwrap();
    assert_eq!(unnamed.via(), Some(&Via::Mcp { client: None }));
}

#[test]
fn unknown_relays_and_fields_are_refused() {
    for invalid in [
        r#"{"method":"status","via":{"lend":{}}}"#,
        r#"{"method":"status","via":{"mcp":{"client":"x","as":"user"}}}"#,
        r#"{"method":"status","via":"mcp"}"#,
    ] {
        assert!(
            serde_json::from_str::<Request>(invalid).is_err(),
            "{invalid}"
        );
    }
}

/// Feedback carries `via` itself, every other family on its caller, and
/// setting it then clearing it leaves a direct request.
#[test]
fn every_family_carries_the_relay_it_was_given() {
    let feedback = Request::Feedback(FeedbackRequest {
        pane_id: "w_1:p1".into(),
        daemon_socket: None,
        wait_seconds: 0,
        via: None,
    });
    let favorite = Request::Favorite(Call {
        caller: Caller::default(),
        op: FavoriteOp::Status {},
    });
    for mut request in [feedback, favorite, Request::Reload(Caller::default())] {
        assert_eq!(request.via(), None);
        request.set_via(Some(mcp("Cursor")));
        assert_eq!(request.via(), Some(&mcp("Cursor")));
        request.set_via(None);
        assert_eq!(request.via(), None);
    }
}

#[test]
fn only_short_printable_client_names_are_valid() {
    assert!(Via::Mcp { client: None }.is_valid());
    assert!(mcp("Claude Code").is_valid());
    assert!(mcp(&"x".repeat(MAX_CLIENT_NAME)).is_valid());
    let long = "x".repeat(MAX_CLIENT_NAME + 1);
    for invalid in ["", "a\nb", "\u{1b}[2J", long.as_str()] {
        assert!(!mcp(invalid).is_valid(), "{invalid:?}");
    }
}
