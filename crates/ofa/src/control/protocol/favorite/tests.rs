#![allow(clippy::unwrap_used)]

use super::*;
use crate::control::protocol::{Call, Caller, Request, Response};

fn call(op: &str) -> String {
    format!(r#"{{"method":"favorite","caller":{{}},"op":{op}}}"#)
}

#[test]
fn requests_round_trip_and_reject_unknown_fields() {
    let status = Request::Favorite(Call {
        caller: Caller::default(),
        op: FavoriteOp::Status {},
    });
    assert_eq!(
        serde_json::from_str::<Request>(&call(r#"{"op":"status"}"#)).unwrap(),
        status
    );
    let on = Request::Favorite(Call {
        caller: Caller::default(),
        op: FavoriteOp::Set {
            pane: Some("w1:p2".into()),
            favorite: true,
        },
    });
    let text = serde_json::to_string(&on).unwrap();
    assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), on);

    for bad in [
        r#"{"op":"status","pane":"w1:p2"}"#,
        r#"{"op":"set","favorite":"yes"}"#,
        r#"{"op":"delete"}"#,
    ] {
        assert!(
            serde_json::from_str::<Request>(&call(bad)).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn replies_round_trip() {
    for reply in [
        Reply::Status {
            panes: vec!["w1:p1".into(), "w1:p2".into()],
        },
        Reply::Changed {
            pane: "w1:p2".into(),
            favorite: false,
        },
    ] {
        let resp = Response::Favorite { reply };
        let encoded = serde_json::to_string(&resp).unwrap();
        assert_eq!(serde_json::from_str::<Response>(&encoded).unwrap(), resp);
    }
}
