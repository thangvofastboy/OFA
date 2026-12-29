//! `remote peer run`'s answer: the peer's `--json` output on success, and
//! its refusal, with its reason and host, as a typed error otherwise.
use super::*;
use crate::control::ErrorCode;
use serde_json::json;

#[test]
fn a_success_prints_the_peers_json() {
    let output = local::peer_answer("desk", 200, json!({ "tabs": [] })).unwrap();
    assert_eq!(output.parts().1, &json!({ "tabs": [] }));
}

#[test]
fn a_refusal_keeps_its_reason_and_says_which_computer() {
    for (status, body, code) in [
        (
            403,
            json!({ "error": "confirm_on_computer", "message": "Confirm it" }),
            ErrorCode::Unsupported,
        ),
        (
            400,
            json!({ "error": "bad_command", "message": "No" }),
            ErrorCode::InvalidRequest,
        ),
        (
            422,
            json!({ "error": "rejected", "code": "not_found", "message": "Gone" }),
            ErrorCode::NotFound,
        ),
        (
            503,
            json!({ "error": "switching", "message": "Wait" }),
            ErrorCode::Busy,
        ),
        (500, json!({}), ErrorCode::Failed),
    ] {
        let Err(crate::Error::ControlRejected { code: got, message }) =
            local::peer_answer("desk", status, body.clone())
        else {
            panic!("{status} was not a typed refusal");
        };
        assert_eq!(got, code, "{status}");
        assert!(message.starts_with("desk: "), "{message}");
        if let Some(reason) = body["error"].as_str() {
            assert!(message.ends_with(&format!("({reason})")), "{message}");
        }
    }
}

#[test]
fn a_confirm_asked_in_the_window_is_not_a_failure() {
    let answer = json!({ "confirm": "in_window", "host": "desk", "text": "On desk: Quit OFA" });
    let output = local::peer_answer("desk", 428, answer.clone()).unwrap();
    assert_eq!(output.parts().1, &answer);
    // Any other 428 is still a refusal.
    assert!(local::peer_answer("desk", 428, json!({ "error": "confirm_required" })).is_err());
}
