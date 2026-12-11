#![allow(clippy::unwrap_used)]
use super::*;
use crate::control::protocol::{Call, Caller, MAX_MESSAGE, MAX_WAIT_SECONDS, Request, Response};

mod activity;

fn call(op: &str) -> String {
    format!(r#"{{"method":"claude","caller":{{}},"op":{op}}}"#)
}

pub(crate) fn sample() -> Status {
    Status {
        breakdown: Breakdown::Split {
            estimated: true,
            memory: 1_200,
            messages: 40_000,
            skills: 800,
            system_and_tools: 14_000,
        },
        connectors: vec![ConnectorRow {
            name: "github".into(),
            scope: Scope::User,
            transport: Transport::Http,
        }],
        connectors_omitted: 0,
        found_by: None,
        free: Some(900_000),
        autocompact: Some(33_000),
        memory_files: 3,
        model: "claude-opus-5-5".into(),
        notes: vec!["a note".into()],
        pane: "w1:p2".into(),
        profile: Profile::Swap {
            name: "work".into(),
        },
        skills: 5,
        used: 56_000,
        window: Some(WindowSize {
            inferred: true,
            tokens: 1_000_000,
        }),
    }
}

#[test]
fn requests_have_a_stable_wire_form() {
    let open = Request::Claude(Call {
        caller: Caller::default(),
        op: ClaudeOp::Open,
    });
    assert_eq!(
        serde_json::from_str::<Request>(&call(r#"{"op":"open"}"#)).unwrap(),
        open
    );
    let bare: Request = serde_json::from_str(&call(r#"{"op":"status"}"#)).unwrap();
    assert!(matches!(
        bare,
        Request::Claude(Call {
            op: ClaudeOp::Status { pane: None },
            ..
        })
    ));
    let named: Request = serde_json::from_str(&call(r#"{"op":"status","pane":"w1:p2"}"#)).unwrap();
    assert!(matches!(
        &named,
        Request::Claude(Call { op: ClaudeOp::Status { pane: Some(pane) }, .. }) if pane == "w1:p2"
    ));
    assert_eq!(named.wait_seconds(), STATUS_WITHIN_SECONDS);
    const { assert!(STATUS_WITHIN_SECONDS <= MAX_WAIT_SECONDS) };
    assert_eq!(open.wait_seconds(), 0);
    assert_eq!(
        serde_json::from_str::<Request>(&serde_json::to_string(&named).unwrap()).unwrap(),
        named
    );
}

#[test]
fn unknown_operations_and_fields_are_rejected() {
    for invalid in [
        r#"{"op":"delete"}"#,
        r#"{"op":"status","wait_seconds":3}"#,
        r#"{"op":"status","pane":3}"#,
        r#"{}"#,
    ] {
        assert!(
            serde_json::from_str::<Request>(&call(invalid)).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn replies_round_trip_and_mark_the_split_estimated() {
    let reply = Response::Claude {
        reply: Reply::Status {
            status: Box::new(sample()),
        },
    };
    let text = serde_json::to_string(&reply).unwrap();
    assert!(text.contains(r#""estimated":true"#));
    assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), reply);
    let whole = Breakdown::Whole {
        reason: Unusable::Compacted,
        total: 9,
    };
    assert_eq!(
        serde_json::to_string(&whole).unwrap(),
        r#"{"kind":"whole","reason":"compacted","total":9}"#
    );
    let opened = Response::Claude {
        reply: Reply::Opened { already_open: true },
    };
    assert_eq!(
        serde_json::from_str::<Response>(&serde_json::to_string(&opened).unwrap()).unwrap(),
        opened
    );
}

#[test]
fn a_full_reply_fits_one_message() {
    let mut status = sample();
    status.connectors = (0..MAX_CONNECTORS)
        .map(|n| ConnectorRow {
            name: "n".repeat(128) + &n.to_string(),
            scope: Scope::Local,
            transport: Transport::Stdio,
        })
        .collect();
    status.notes = vec!["x".repeat(1_000); MAX_NOTES];
    let text = serde_json::to_string(&Response::Claude {
        reply: Reply::Status {
            status: Box::new(status),
        },
    })
    .unwrap();
    assert!(text.len() < MAX_MESSAGE, "{}", text.len());
}
