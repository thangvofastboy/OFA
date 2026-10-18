use super::*;
use crate::ledger::{Entry, TimelineKind};

fn entry(seq: i64, kind: TimelineKind, payload: serde_json::Value) -> Entry {
    Entry {
        seq,
        repo: uuid::Uuid::nil(),
        run: "r1".into(),
        at: chrono::Utc::now(),
        kind,
        actor: "user".into(),
        payload,
    }
}

#[test]
fn the_timeline_moves_each_gate_through_its_rounds() {
    let gate = |round: u32| serde_json::json!({ "gate": "e2e", "round": round, "max_rounds": 3 });
    let mut failed = gate(1);
    failed["findings"] = 4.into();
    let entries = vec![
        entry(1, TimelineKind::Dispatched, serde_json::json!({})),
        entry(2, TimelineKind::GateStarted, gate(1)),
    ];
    assert_eq!(
        from_entries(&entries, GateKind::E2e),
        GateState::Running { round: 1, max: 3 }
    );
    assert_eq!(from_entries(&entries, GateKind::Review), GateState::Pending);
    let mut entries = entries;
    entries.push(entry(3, TimelineKind::GateFailed, failed.clone()));
    assert_eq!(
        from_entries(&entries, GateKind::E2e),
        GateState::Failed {
            round: 1,
            max: 3,
            findings: 4
        }
    );
    entries.push(entry(4, TimelineKind::FixTaskCreated, failed));
    assert_eq!(
        from_entries(&entries, GateKind::E2e),
        GateState::Fixing { round: 1, max: 3 }
    );
    entries.push(entry(5, TimelineKind::GateStarted, gate(2)));
    let mut passed = gate(2);
    passed["flaky"] = 1.into();
    entries.push(entry(6, TimelineKind::GatePassed, passed));
    assert_eq!(
        from_entries(&entries, GateKind::E2e),
        GateState::Passed { round: 2, flaky: 1 }
    );
    entries.push(entry(
        7,
        TimelineKind::GateError,
        serde_json::json!({ "gate": "review", "round": 1, "reason": "ocr was not found" }),
    ));
    assert_eq!(
        from_entries(&entries, GateKind::Review),
        GateState::Error {
            reason: "ocr was not found".into()
        }
    );
}

#[test]
fn gate_entries_summarize_on_one_line() {
    let mut failed = serde_json::json!({ "gate": "review", "round": 2, "max_rounds": 3 });
    failed["findings"] = 5.into();
    let summary = entry(1, TimelineKind::GateFailed, failed)
        .summary()
        .unwrap();
    assert!(summary.contains("review") && summary.contains('5') && summary.contains("2/3"));
    let error = serde_json::json!({ "gate": "e2e", "round": 1, "reason": "e2e was not found" });
    assert_eq!(
        entry(2, TimelineKind::GateError, error)
            .summary()
            .as_deref(),
        Some("e2e was not found")
    );
}

#[test]
fn chips_name_the_round() {
    assert_eq!(
        GateState::Failed {
            round: 2,
            max: 3,
            findings: 1
        }
        .label(),
        "failed 2/3"
    );
    assert_eq!(
        GateState::Running { round: 1, max: 3 }.label(),
        "running 1/3"
    );
    assert_eq!(GateState::Passed { round: 1, flaky: 0 }.key(), "passed");
}
