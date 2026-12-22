//! `task open` and the fields of the task actions: the request reads as the
//! client sends it, a spawn may answer reason `paused`, and the version
//! says the shapes changed.
use super::*;

#[test]
fn open_reads_with_and_without_an_id_and_asks_no_wait() {
    assert_eq!(op(r#"{"op":"open"}"#), TaskOp::Open { id: None });
    assert_eq!(op(r#"{"op":"open","id":3}"#), TaskOp::Open { id: Some(3) });
    let bare = serde_json::to_string(&TaskOp::Open { id: None }).unwrap();
    assert_eq!(bare, r#"{"op":"open"}"#);
    let open = TaskOp::Open { id: Some(3) };
    let text = serde_json::to_string(&open).unwrap();
    assert_eq!(serde_json::from_str::<TaskOp>(&text).unwrap(), open);
    assert_eq!(open.wait_seconds(), 0);
    for bad in [r#"{"op":"open","id":"3"}"#, r#"{"op":"open","root":1}"#] {
        assert!(request(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_spawn_in_a_paused_tree_answers_reason_paused() {
    let text =
        r#"{"status":"task","reply":{"kind":"spawned","id":4,"reason":"paused","state":"queued"}}"#;
    let Response::Task {
        reply: Reply::Spawned(spawned),
    } = serde_json::from_str::<Response>(text).unwrap()
    else {
        panic!("{text}");
    };
    assert_eq!(spawned.reason, Some(Reason::Paused));
    assert_eq!(spawned.state, TaskState::Queued);
}

#[test]
fn the_task_actions_raise_the_protocol_version() {
    const { assert!(crate::control::protocol::PROTOCOL_VERSION >= 11) };
}
