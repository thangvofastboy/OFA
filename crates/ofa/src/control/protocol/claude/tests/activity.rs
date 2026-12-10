//! `claude activity` on the wire: the request's form and wait, and a reply
//! at every cap fitting one message.
use super::*;
use crate::claude_session::activity::{Job, MAX_FILES, MAX_ITEMS, State, Step, StepStatus};

#[test]
fn the_activity_request_has_a_stable_wire_form() {
    let named: Request =
        serde_json::from_str(&call(r#"{"op":"activity","pane":"w1:p2"}"#)).unwrap();
    assert!(matches!(
        &named,
        Request::Claude(Call { op: ClaudeOp::Activity { pane: Some(pane) }, .. }) if pane == "w1:p2"
    ));
    assert_eq!(named.wait_seconds(), STATUS_WITHIN_SECONDS);
    let bare: Request = serde_json::from_str(&call(r#"{"op":"activity"}"#)).unwrap();
    assert!(matches!(
        bare,
        Request::Claude(Call {
            op: ClaudeOp::Activity { pane: None },
            ..
        })
    ));
}

#[test]
fn a_full_activity_reply_fits_one_message() {
    // Four bytes a character, at the longest label the reader keeps.
    let wide = "\u{1d11e}".repeat(120);
    let job = Job {
        ended: Some(i64::MAX),
        label: wide.clone(),
        started: Some(i64::MIN),
        state: State::Stopped,
    };
    let activity = Activity {
        changed_files: vec![wide.clone(); MAX_FILES],
        plan: vec![
            Step {
                status: StepStatus::InProgress,
                text: "\u{1d11e}".repeat(41),
            };
            MAX_ITEMS
        ],
        shells: vec![job.clone(); MAX_ITEMS],
        sub_agents: vec![job; MAX_ITEMS],
    };
    let reply = Response::Claude {
        reply: Reply::Activity {
            activity: Box::new(ActivityReport::new("w1:p2".into(), activity)),
        },
    };
    let text = serde_json::to_string(&reply).unwrap();
    assert!(text.len() < MAX_MESSAGE, "{}", text.len());
    assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), reply);
}
