//! The session's activity from its transcript: each tool's shape, running
//! and ended work, sub-agents' lines and files, caps, and lines of other
//! shapes. Every transcript here is made up.
use super::*;
use crate::claude_session::activity::{
    self, Activity, Job, MAX_FILES, MAX_ITEMS, State, Step, StepStatus, elapsed, parse, running,
};

fn job(label: &str, state: State, started: &str, ended: Option<&str>) -> Job {
    let at = |text: &str| {
        chrono::DateTime::parse_from_rfc3339(text)
            .unwrap()
            .timestamp()
    };
    Job {
        ended: ended.map(at),
        label: label.into(),
        started: Some(at(started)),
        state,
    }
}

fn tool_use(id: &str, name: &str, input: Value) -> Value {
    json!({ "type": "assistant", "cwd": "/work/app",
        "message": { "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }] } })
}

fn tool_result(id: &str, error: bool) -> Value {
    json!({ "type": "user", "message": { "content": [
        { "type": "tool_result", "tool_use_id": id, "is_error": error, "content": "r" }] } })
}

#[test]
fn the_fixture_shows_each_list() {
    let activity = parse(&fixture("activity.jsonl"));
    assert_eq!(
        activity.plan,
        [
            Step {
                status: StepStatus::Completed,
                text: "Read the code".into(),
            },
            Step {
                status: StepStatus::InProgress,
                text: "Write the parser".into(),
            },
            Step {
                status: StepStatus::Pending,
                text: "Test it".into(),
            },
        ]
    );
    assert_eq!(activity.plan_done(), 1);
    assert_eq!(
        activity.sub_agents,
        [
            job(
                "Build the docs",
                State::Done,
                "2026-12-10T10:00:11Z",
                Some("2026-12-10T10:02:00Z"),
            ),
            job(
                "Survey the tests",
                State::Done,
                "2026-12-10T10:00:03Z",
                Some("2026-12-10T10:00:10Z"),
            ),
        ]
    );
    assert_eq!(
        activity.shells,
        [
            job("cargo watch", State::Running, "2026-12-10T10:00:11Z", None),
            job(
                "npm run dev",
                State::Stopped,
                "2026-12-10T10:00:11Z",
                Some("2026-12-10T10:01:00Z"),
            ),
        ]
    );
    assert_eq!(running(&activity.shells), 1);
    assert_eq!(
        activity.changed_files,
        ["/elsewhere/README.md", "notes.txt", "src/lib.rs"]
    );
    assert_eq!(activity.sub_agents[1].elapsed(0), Some(7));
}

#[test]
fn work_without_a_result_runs_and_an_error_fails() {
    let activity = parse(&lines(&[
        tool_use("t1", "Agent", json!({ "description": "one" })),
        tool_use("t2", "Task", json!({ "subagent_type": "two" })),
        tool_use(
            "t3",
            "Bash",
            json!({ "command": "sleep 9", "run_in_background": true }),
        ),
        tool_result("t2", true),
        tool_result("t3", true),
    ]));
    let states: Vec<_> = activity
        .sub_agents
        .iter()
        .map(|job| (job.label.as_str(), job.state))
        .collect();
    assert_eq!(states, [("one", State::Running), ("two", State::Failed)]);
    assert_eq!(activity.shells[0].state, State::Failed);
    // No times in the lines: nothing to measure.
    assert_eq!(activity.sub_agents[0].elapsed(100), None);
}

#[test]
fn a_notification_for_unknown_work_or_status_changes_nothing() {
    let activity = parse(&lines(&[
        tool_use("t1", "Agent", json!({ "description": "one" })),
        prompt(
            "<task-notification><tool-use-id>other</tool-use-id><status>completed</status></task-notification>",
        ),
        prompt(
            "<task-notification><tool-use-id>t1</tool-use-id><status>pondering</status></task-notification>",
        ),
    ]));
    assert_eq!(activity.sub_agents[0].state, State::Running);
}

#[test]
fn lists_are_capped_and_text_is_cleaned() {
    let mut values = Vec::new();
    for n in 0..MAX_ITEMS + 10 {
        values.push(tool_use(
            &format!("a{n}"),
            "Agent",
            json!({ "description": "x" }),
        ));
    }
    for n in 0..MAX_FILES + 10 {
        values.push(tool_use(
            &format!("e{n}"),
            "Edit",
            json!({ "file_path": format!("/work/app/f{n}.rs") }),
        ));
    }
    values.push(tool_use(
        "long",
        "Bash",
        json!({ "command": format!("\u{1b}[31m{}", "y".repeat(500)), "run_in_background": true }),
    ));
    let activity = parse(&lines(&values));
    assert_eq!(activity.sub_agents.len(), MAX_ITEMS);
    assert_eq!(activity.changed_files.len(), MAX_FILES);
    // Without times, the last line written is the newest.
    assert_eq!(activity.changed_files[0], format!("f{}.rs", MAX_FILES + 9));
    let label = &activity.shells[0].label;
    assert!(!label.contains('\u{1b}'));
    assert!(label.chars().count() <= 120);
}

#[test]
fn lines_of_other_shapes_yield_nothing() {
    let mut bytes = b"\xff\xfe not json\n{\"type\":\"assistant\",\"message\":7}\n".to_vec();
    bytes.extend_from_slice(&lines(&[
        json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use" }] } }),
        tool_use("p", "TodoWrite", json!({ "todos": "not a list" })),
        tool_use("q", "Edit", json!({ "file_path": 3 })),
    ]));
    bytes.extend_from_slice(b"{\"type\":\"user\",\"message\":{\"content\":[");
    assert_eq!(parse(&bytes), Activity::default());
}

#[test]
fn a_sub_agent_file_adds_its_edits_only() {
    let home = Home::new();
    let path = home.transcript(&lines(&[tool_use(
        "e1",
        "Edit",
        json!({ "file_path": "/work/app/main.rs" }),
    )]));
    let folder = path.with_extension("").join("subagents");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("agent-a1.jsonl"),
        lines(&[
            tool_use("s1", "Write", json!({ "file_path": "/work/app/sub.rs" })),
            tool_use("s2", "Agent", json!({ "description": "nested" })),
            tool_use(
                "s3",
                "TodoWrite",
                json!({ "todos": [{ "content": "c", "status": "pending" }] }),
            ),
        ]),
    )
    .unwrap();
    fs::write(
        folder.join("notes.jsonl"),
        lines(&[tool_use(
            "n1",
            "Write",
            json!({ "file_path": "/work/app/no.rs" }),
        )]),
    )
    .unwrap();
    let located = crate::claude_session::locate::find(&home.roots(), &Session::Path(path)).unwrap();
    let activity = activity::read(&located).unwrap();
    assert_eq!(activity.changed_files, ["sub.rs", "main.rs"]);
    assert!(activity.sub_agents.is_empty());
    assert!(activity.plan.is_empty());
}

#[test]
fn elapsed_is_short() {
    assert_eq!(elapsed(-3), "0s");
    assert_eq!(elapsed(45), "45s");
    assert_eq!(elapsed(720), "12m");
    assert_eq!(elapsed(7_500), "2h 05m");
}
