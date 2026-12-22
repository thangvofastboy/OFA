#![allow(clippy::unwrap_used)]
use super::*;
use crate::control::protocol::{Call, MAX_WAIT_SECONDS, Request, Response};

mod open;
mod profiles;

fn request(op: &str) -> Result<Request, serde_json::Error> {
    serde_json::from_str(&format!(r#"{{"method":"task","caller":{{}},"op":{op}}}"#))
}

fn op(text: &str) -> TaskOp {
    match request(text).unwrap() {
        Request::Task(Call { op, .. }) => op,
        other => panic!("{other:?}"),
    }
}

#[test]
fn task_requests_read_as_the_client_sends_them() {
    assert_eq!(
        op(r#"{"op":"spawn","role":"design","after":2,"prompt":"Design it"}"#),
        TaskOp::Spawn {
            after: Some(2),
            effort: None,
            kind: None,
            model: None,
            profile: None,
            prompt: "Design it".into(),
            role: Some("design".into()),
        }
    );
    assert_eq!(
        op(r#"{"op":"report","status":"failed","text":"no"}"#),
        TaskOp::Report {
            allow_dirty: false,
            cancel_children: false,
            status: ReportStatus::Failed,
            text: "no".into(),
        }
    );
    assert_eq!(op(r#"{"op":"cancel","id":4}"#), TaskOp::Cancel { id: 4 });
    assert_eq!(
        op(r#"{"op":"wait"}"#),
        TaskOp::Wait {
            id: None,
            wait_seconds: 0,
        }
    );
    let start = op(r#"{"op":"start","goal":"Add CSV","limits":{"max_running":2}}"#);
    let TaskOp::Start(draft) = start else {
        panic!("{start:?}");
    };
    assert_eq!(draft.goal, "Add CSV");
    assert_eq!(draft.limits.max_running, Some(2));
    assert_eq!(draft.limits.max_total, None);
}

#[test]
fn task_requests_round_trip_and_leave_absent_options_off_the_wire() {
    let spawn = TaskOp::Spawn {
        after: None,
        effort: None,
        kind: Some("codex".into()),
        model: None,
        profile: None,
        prompt: "x".into(),
        role: None,
    };
    let text = serde_json::to_string(&spawn).unwrap();
    assert_eq!(text, r#"{"op":"spawn","kind":"codex","prompt":"x"}"#);
    assert_eq!(serde_json::from_str::<TaskOp>(&text).unwrap(), spawn);
    let report = TaskOp::Report {
        allow_dirty: true,
        cancel_children: false,
        status: ReportStatus::Done,
        text: "ok".into(),
    };
    let text = serde_json::to_string(&report).unwrap();
    assert_eq!(serde_json::from_str::<TaskOp>(&text).unwrap(), report);
    let start = TaskOp::Start(StartDraft {
        goal: "g".into(),
        ..StartDraft::default()
    });
    assert_eq!(
        serde_json::to_string(&start).unwrap(),
        r#"{"op":"start","goal":"g","limits":{}}"#
    );
}

#[test]
fn malformed_task_requests_are_refused() {
    for bad in [
        r#"{"op":"spawn"}"#,
        r#"{"op":"spawn","prompt":"x","extra":1}"#,
        r#"{"op":"report","status":"maybe","text":"x"}"#,
        r#"{"op":"report","text":"x"}"#,
        r#"{"op":"cancel"}"#,
        r#"{"op":"approve","id":1}"#,
        r#"{"op":"start","goal":"g","limits":{"max_children":1}}"#,
    ] {
        assert!(request(bad).is_err(), "{bad}");
    }
}

#[test]
fn spawn_and_report_wait_for_their_launch_and_wait_for_its_bound() {
    let wait = |text: &str| request(text).unwrap().wait_seconds();
    assert_eq!(wait(r#"{"op":"spawn","prompt":"x"}"#), SPAWN_SECONDS);
    assert_eq!(
        wait(r#"{"op":"report","status":"done","text":"x"}"#),
        REPORT_SECONDS
    );
    assert_eq!(
        wait(r#"{"op":"wait","wait_seconds":30}"#),
        30 + WAIT_GRACE_SECONDS
    );
    assert_eq!(polled_seconds(30), 30);
    assert_eq!(polled_seconds(99999) + WAIT_GRACE_SECONDS, MAX_WAIT_SECONDS);
    assert_eq!(
        wait(r#"{"op":"wait","wait_seconds":99999}"#),
        MAX_WAIT_SECONDS
    );
    assert_eq!(wait(r#"{"op":"cancel","id":1}"#), 0);
}

#[test]
fn task_replies_round_trip_with_ledger_names() {
    let spawned = Response::Task {
        reply: Reply::Spawned(Box::new(Spawned {
            after: None,
            branch: None,
            id: 5,
            pane: None,
            profile: None,
            reason: Some(Reason::KindNotAllowed),
            state: TaskState::AwaitingApproval,
            warning: None,
        })),
    };
    let text = serde_json::to_string(&spawned).unwrap();
    assert_eq!(
        text,
        r#"{"status":"task","reply":{"kind":"spawned","id":5,"reason":"kind_not_allowed","state":"awaiting_approval"}}"#
    );
    assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), spawned);
    let reported = Response::Task {
        reply: Reply::Reported(Reported {
            cancelled: vec![3],
            id: 2,
            state: TaskState::Failed,
        }),
    };
    let text = serde_json::to_string(&reported).unwrap();
    assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), reported);
    let asked = Response::Task {
        reply: Reply::Asked,
    };
    let text = serde_json::to_string(&asked).unwrap();
    assert_eq!(text, r#"{"status":"task","reply":{"kind":"asked"}}"#);
    assert!(
        serde_json::from_str::<Response>(
            r#"{"status":"task","reply":{"kind":"spawned","id":1,"state":"sleeping"}}"#
        )
        .is_err()
    );
}

#[test]
fn an_ended_reply_names_ids_and_states_only() {
    let ended = Response::Task {
        reply: Reply::Ended(Ended {
            tasks: vec![EndedTask {
                id: 7,
                reason: None,
                report_status: Some(ReportStatus::Failed),
                state: TaskState::Failed,
            }],
        }),
    };
    let text = serde_json::to_string(&ended).unwrap();
    assert_eq!(
        text,
        r#"{"status":"task","reply":{"kind":"ended","tasks":[{"id":7,"report_status":"failed","state":"failed"}]}}"#
    );
    assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), ended);
    let none = Response::Task {
        reply: Reply::Ended(Ended::default()),
    };
    let text = serde_json::to_string(&none).unwrap();
    assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), none);
    assert!(
        serde_json::from_str::<Response>(
            r#"{"status":"task","reply":{"kind":"ended","tasks":[{"id":1,"state":"asleep"}]}}"#
        )
        .is_err()
    );
}
