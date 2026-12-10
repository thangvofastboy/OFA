//! `claude activity` as text and JSON: each list with its counts, and what
//! an empty session says.
use super::super::text::activity;
use crate::{
    claude_session::activity::{Activity, Job, State, Step, StepStatus},
    control::protocol::claude::ActivityReport,
};

fn report() -> ActivityReport {
    ActivityReport::new(
        "w1:p2".into(),
        Activity {
            changed_files: vec!["src/lib.rs".into()],
            plan: vec![
                Step {
                    status: StepStatus::Completed,
                    text: "Read".into(),
                },
                Step {
                    status: StepStatus::InProgress,
                    text: "Write".into(),
                },
            ],
            shells: Vec::new(),
            sub_agents: vec![Job {
                ended: Some(107),
                label: "Survey".into(),
                started: Some(100),
                state: State::Done,
            }],
        },
    )
}

#[test]
fn each_list_prints_with_its_counts() {
    let text = activity(&report());
    for line in [
        "Activity of the Claude Code session in pane w1:p2",
        "Plan 1/2:",
        "  [x] Read",
        "  [>] Write",
        "Sub-agents (0 running):",
        "  done          7s  Survey",
        "Shells: none",
        "Changed files (1):",
        "  src/lib.rs",
    ] {
        assert!(
            text.lines().any(|shown| shown == line),
            "{line:?} in {text}"
        );
    }
}

#[test]
fn json_carries_the_arrays_and_counts() {
    let value = serde_json::to_value(report()).unwrap();
    assert_eq!(value["pane"], "w1:p2");
    assert_eq!(value["plan"][1]["status"], "in_progress");
    assert_eq!(value["sub_agents"][0]["state"], "done");
    assert_eq!(value["counts"]["plan_done"], 1);
    assert_eq!(value["counts"]["changed_files"], 1);
    assert_eq!(value["counts"]["shells_running"], 0);
    let back: ActivityReport = serde_json::from_value(value).unwrap();
    assert_eq!(back, report());
}
