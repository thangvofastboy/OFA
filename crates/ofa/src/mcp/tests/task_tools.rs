use super::*;
use crate::cli::control::{MAX_WAIT, ReportText, TaskCommand};
use crate::ledger::{MAX_TEXT_BYTES, ReportStatus};
use crate::mcp::tools::Effect;

fn task(name: &str, arguments: Value) -> TaskCommand {
    match build(name, arguments).unwrap() {
        ControlCommand::Task(command) => command,
        other => panic!("{name} built {other:?}"),
    }
}

#[test]
fn task_wait_takes_any_sub_task_and_only_checks_by_default() {
    assert_eq!(
        task("task_wait", json!({})),
        TaskCommand::Wait { id: None, wait: 0 }
    );
    assert_eq!(
        task("task_wait", json!({ "id": 4, "wait_seconds": MAX_WAIT })),
        TaskCommand::Wait {
            id: Some(4),
            wait: MAX_WAIT,
        }
    );
    assert!(matches!(
        build("task_wait", json!({ "wait_seconds": MAX_WAIT + 1 })),
        Err(Error::Range {
            name: "wait_seconds",
            ..
        })
    ));
}

#[test]
fn task_report_takes_its_text_and_never_a_file() {
    assert_eq!(
        task("task_report", json!({ "text": "Done: see the branch" })),
        TaskCommand::Report {
            allow_dirty: false,
            cancel_children: false,
            status: ReportStatus::Done,
            text: ReportText::Text("Done: see the branch".into()),
        }
    );
    assert!(matches!(
        build("task_report", json!({ "text": "x", "file": "/etc/passwd" })),
        Err(Error::Unknown { .. })
    ));
    assert!(matches!(
        build("task_report", json!({ "text": "x", "status": "maybe" })),
        Err(Error::Choice { name: "status", .. })
    ));
    assert!(matches!(
        build(
            "task_report",
            json!({ "text": "x".repeat(MAX_TEXT_BYTES + 1) })
        ),
        Err(Error::TooLong { name: "text", .. })
    ));
}

#[test]
fn task_ids_are_positive() {
    for (name, arguments) in [
        ("task_show", json!({ "id": 0 })),
        ("task_list", json!({ "root": 0 })),
        ("task_spawn", json!({ "prompt": "x", "after": 0 })),
        ("task_wait", json!({ "id": -1 })),
    ] {
        assert!(
            matches!(build(name, arguments.clone()), Err(Error::Range { .. })),
            "{name} with {arguments}"
        );
    }
    assert_eq!(
        task("task_show", json!({ "id": i64::MAX })),
        TaskCommand::Show { id: i64::MAX }
    );
}

#[test]
fn only_listing_and_showing_tasks_read_alone() {
    for spec in tools::all().filter(|spec| spec.name.starts_with("task_")) {
        let reads = matches!(spec.name, "task_list" | "task_show");
        assert_eq!(spec.effect == Effect::Reads, reads, "{}", spec.name);
    }
    // Starting and cancelling are the user's, in OFA's own dialogs.
    assert!(tools::find("task_start").is_none());
    assert!(tools::find("task_cancel").is_none());
}
