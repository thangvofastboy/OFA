use super::*;
use crate::pull_request::MergeMethod;

fn wire(op: HostOp) -> String {
    let request = Request::Host(Call {
        caller: Caller::default(),
        op,
    });
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
    text
}

#[test]
fn merge_and_queue_requests_name_only_what_the_dialog_needs() {
    assert!(wire(HostOp::PrMerge { method: None }).ends_with(r#""op":{"op":"pr_merge"}}"#));
    assert!(
        wire(HostOp::PrMerge {
            method: Some(MergeMethod::Squash)
        })
        .ends_with(r#""op":{"op":"pr_merge","method":"squash"}}"#)
    );
    assert!(wire(HostOp::PrQueue).ends_with(r#""op":{"op":"pr_queue"}}"#));
    assert_eq!(HostOp::PrQueue.wait_seconds(), 0);
}

#[test]
fn an_unknown_merge_method_or_field_is_refused() {
    for invalid in [
        r#"{"method":"host","caller":{},"op":{"op":"pr_merge","method":"octopus"}}"#,
        r#"{"method":"host","caller":{},"op":{"op":"pr_merge","confirm":true}}"#,
    ] {
        assert!(
            serde_json::from_str::<Request>(invalid).is_err(),
            "{invalid}"
        );
    }
}
