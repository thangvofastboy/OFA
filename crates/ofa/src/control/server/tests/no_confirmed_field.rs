//! A remote confirm is never a request of the control socket: no field of a
//! request carries a ticket or a confirmation, whoever claims to relay it,
//! so nothing local can skip the dialog by asking on the socket. Such a
//! field is refused, or, on a unit op, where serde's internal tag ignores
//! extra fields, dropped: the request is then the one without it.
#![allow(clippy::unwrap_used)]
use crate::control::protocol::Request;
use serde_json::{Value, json};

fn quit(via: Value) -> Value {
    json!({
        "method": "app",
        "caller": { "via": via },
        "op": { "op": "quit" },
    })
}

fn parsed(request: &Value) -> Option<Request> {
    serde_json::from_value::<Request>(request.clone()).ok()
}

/// Refused, or the same request as `plain`.
fn carries_nothing(request: &Value, plain: &Request) -> bool {
    parsed(request).is_none_or(|request| request == *plain)
}

#[test]
fn a_ticket_or_confirmation_is_no_field_of_a_request() {
    for via in [
        Value::Null,
        json!({ "mcp": { "client": "Claude" } }),
        json!({ "remote": { "device": "Phone" } }),
    ] {
        let plain = quit(via.clone());
        let request = parsed(&plain).unwrap();
        for field in ["ticket", "confirmed", "confirm"] {
            let mut top = plain.clone();
            top[field] = json!("0123456789abcdef0123456789abcdef");
            assert!(parsed(&top).is_none(), "{top}");
            let mut caller = plain.clone();
            caller["caller"][field] = json!(true);
            assert!(parsed(&caller).is_none(), "{caller}");
            let mut op = plain.clone();
            op["op"][field] = json!(true);
            assert!(carries_nothing(&op, &request), "{op}");
        }
    }
}

#[test]
fn a_ticket_or_confirmation_is_no_field_of_a_restore_request() {
    for via in [
        Value::Null,
        json!({ "mcp": { "client": "Claude" } }),
        json!({ "remote": { "device": "Phone" } }),
    ] {
        let plain = json!({
            "method": "work",
            "caller": { "via": via },
            "op": { "op": "restore", "id": "0001700000000000" },
        });
        let request = parsed(&plain).unwrap();
        for field in ["ticket", "confirmed", "confirm"] {
            let mut top = plain.clone();
            top[field] = json!("0123456789abcdef0123456789abcdef");
            assert!(parsed(&top).is_none(), "{top}");
            let mut caller = plain.clone();
            caller["caller"][field] = json!(true);
            assert!(parsed(&caller).is_none(), "{caller}");
            let mut op = plain.clone();
            op["op"][field] = json!(true);
            assert!(carries_nothing(&op, &request), "{op}");
        }
    }
}

#[test]
fn a_ticket_or_confirmation_is_no_field_of_a_commit_or_queue_request() {
    for plain_op in [
        json!({ "method": "work", "op": { "op": "commit", "message": "ok" } }),
        json!({ "method": "host", "op": { "op": "pr_queue" } }),
    ] {
        for via in [
            Value::Null,
            json!({ "mcp": { "client": "Claude" } }),
            json!({ "remote": { "device": "Phone" } }),
        ] {
            let mut plain = plain_op.clone();
            plain["caller"] = json!({ "via": via });
            let request = parsed(&plain).unwrap();
            for field in ["ticket", "confirmed", "confirm"] {
                let mut top = plain.clone();
                top[field] = json!("0123456789abcdef0123456789abcdef");
                assert!(parsed(&top).is_none(), "{top}");
                let mut caller = plain.clone();
                caller["caller"][field] = json!(true);
                assert!(parsed(&caller).is_none(), "{caller}");
                let mut op = plain.clone();
                op["op"][field] = json!(true);
                assert!(carries_nothing(&op, &request), "{op}");
            }
        }
    }
}
