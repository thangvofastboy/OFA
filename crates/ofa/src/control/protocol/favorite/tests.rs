#![allow(clippy::unwrap_used)]
use super::*;
use crate::control::protocol::{Call, MAX_MESSAGE, Request, Response};

#[test]
fn favorite_requests_read_as_the_client_sends_them() {
    let on: Request = serde_json::from_str(
        r#"{"method":"favorite","caller":{},"op":{"op":"set","favorite":true,"pane":"w1:p2"}}"#,
    )
    .unwrap();
    assert!(matches!(
        on,
        Request::Favorite(Call { op: FavoriteOp::Set { favorite: true, pane: Some(pane) }, .. }) if pane == "w1:p2"
    ));
    let status: Request =
        serde_json::from_str(r#"{"method":"favorite","caller":{},"op":{"op":"status"}}"#).unwrap();
    assert!(matches!(
        status,
        Request::Favorite(Call {
            op: FavoriteOp::Status {},
            ..
        })
    ));
    let own = serde_json::to_string(&FavoriteOp::Set {
        favorite: false,
        pane: None,
    })
    .unwrap();
    assert_eq!(own, r#"{"op":"set","favorite":false}"#);
    assert_eq!(status.wait_seconds(), 0);
    for bad in [
        r#"{"method":"favorite","caller":{},"op":{"op":"set"}}"#,
        r#"{"method":"favorite","caller":{},"op":{"op":"star","favorite":true}}"#,
        r#"{"method":"favorite","caller":{},"op":{"op":"status","extra":1}}"#,
    ] {
        assert!(serde_json::from_str::<Request>(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_full_status_fits_one_response() {
    let panes = (0..crate::agent_favorites::MAX_FAVORITES)
        .map(|_| "p".repeat(crate::agent_favorites::MAX_ID_BYTES))
        .collect();
    let text = serde_json::to_string(&Response::Favorite {
        reply: Reply::Status { panes },
    })
    .unwrap();
    assert!(text.len() < MAX_MESSAGE, "{}", text.len());
    let changed = serde_json::to_value(Response::Favorite {
        reply: Reply::Changed {
            favorite: true,
            pane: "p3".into(),
        },
    })
    .unwrap();
    assert_eq!(
        changed,
        serde_json::json!({"status":"favorite","reply":{"kind":"changed","favorite":true,"pane":"p3"}})
    );
}
