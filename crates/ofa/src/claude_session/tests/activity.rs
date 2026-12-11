use crate::claude_session::activity::{PlanStatus, WorkStatus, parse_lines};
use serde_json::json;

#[test]
fn parses_plan_agents_background_shells_and_unique_changed_files() {
    let lines = [
        serde_json::to_string(&json!({
            "type": "assistant",
            "message": {
                "content": [
                    {
                        "type": "tool_use",
                        "id": "todo_1",
                        "name": "TodoWrite",
                        "input": {
                            "todos": [
                                { "content": "Inspect code", "status": "completed" },
                                { "content": "Add\u{202E} feature", "status": "in_progress" },
                                { "content": "Verify", "status": "pending" }
                            ]
                        }
                    },
                    {
                        "type": "tool_use",
                        "id": "agent_done",
                        "name": "Agent",
                        "input": { "description": "Explore crate" }
                    },
                    {
                        "type": "tool_use",
                        "id": "agent_run",
                        "name": "Task",
                        "input": { "description": "Review diff" }
                    },
                    {
                        "type": "tool_use",
                        "id": "bash_fg",
                        "name": "Bash",
                        "input": { "command": "cargo fmt" }
                    },
                    {
                        "type": "tool_use",
                        "id": "bash_bg",
                        "name": "Bash",
                        "input": { "command": "cargo watch", "run_in_background": true }
                    },
                    {
                        "type": "tool_use",
                        "id": "edit_1",
                        "name": "Edit",
                        "input": { "file_path": "src/a.rs" }
                    }
                ]
            }
        }))
        .unwrap(),
        "not json at all".to_owned(),
        serde_json::to_string(&json!({
            "type": "user",
            "message": {
                "content": [
                    { "type": "tool_result", "tool_use_id": "agent_done", "is_error": false },
                    { "type": "tool_result", "tool_use_id": "bash_bg", "is_error": true }
                ]
            }
        }))
        .unwrap(),
        serde_json::to_string(&json!({
            "type": "assistant",
            "message": {
                "content": [
                    {
                        "type": "tool_use",
                        "id": "write_1",
                        "name": "Write",
                        "input": { "file_path": "src/b.rs" }
                    },
                    {
                        "type": "tool_use",
                        "id": "edit_2",
                        "name": "MultiEdit",
                        "input": { "file_path": "src/a.rs" }
                    }
                ]
            }
        }))
        .unwrap(),
    ]
    .join("\n");

    let activity = parse_lines(&lines);
    assert_eq!(activity.plan_progress(), (1, 3));
    assert_eq!(activity.plan[1].status, PlanStatus::InProgress);
    assert_eq!(activity.plan[1].content, "Add feature");

    // Running sub-agent comes first.
    assert_eq!(activity.sub_agents.len(), 2);
    assert_eq!(activity.sub_agents[0].description, "Review diff");
    assert_eq!(activity.sub_agents[0].status, WorkStatus::Running);
    assert_eq!(activity.sub_agents[1].status, WorkStatus::Done);

    // Only background Bash is listed.
    assert_eq!(activity.shells.len(), 1);
    assert_eq!(activity.shells[0].command, "cargo watch");
    assert_eq!(activity.shells[0].status, WorkStatus::Failed);

    // Changed files are deduplicated, newest first.
    let paths: Vec<&str> = activity
        .changed_files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, vec!["src/a.rs", "src/b.rs"]);
}
