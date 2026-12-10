#![allow(clippy::unwrap_used)]
use super::*;
use crate::control::protocol::{Call, Request};

#[test]
fn security_requests_read_as_the_client_sends_them() {
    let all: Request =
        serde_json::from_str(r#"{"method":"security","caller":{},"op":{"op":"list"}}"#).unwrap();
    assert!(matches!(
        all,
        Request::Security(Call {
            op: SecurityOp::List {
                repo: None,
                min_severity: None
            },
            ..
        })
    ));
    let narrowed = SecurityOp::List {
        repo: Some("octo/a".into()),
        min_severity: Some(Severity::High),
    };
    let text = serde_json::to_string(&narrowed).unwrap();
    assert_eq!(
        text,
        r#"{"op":"list","repo":"octo/a","min_severity":"high"}"#
    );
    assert_eq!(serde_json::from_str::<SecurityOp>(&text).unwrap(), narrowed);
    assert_eq!(all.wait_seconds(), 0);
    for bad in [
        r#"{"method":"security","caller":{},"op":{"op":"dismiss"}}"#,
        r#"{"method":"security","caller":{},"op":{"op":"list","extra":1}}"#,
        r#"{"method":"security","caller":{},"op":{"op":"list","min_severity":"urgent"}}"#,
    ] {
        assert!(serde_json::from_str::<Request>(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_reply_keeps_its_shape_on_the_wire() {
    let reply = Reply::List {
        read_at: None,
        repositories: vec![Repository {
            name: "octo/a".into(),
            url: "https://github.com/octo/a/security/dependabot".into(),
            state: State::Hidden,
            total: 0,
            error: None,
            alerts: Vec::new(),
        }],
        cut: false,
    };
    let text = serde_json::to_string(&reply).unwrap();
    assert!(text.contains(r#""state":"hidden""#), "{text}");
    assert!(!text.contains("error"), "{text}");
    assert_eq!(serde_json::from_str::<Reply>(&text).unwrap(), reply);
}
