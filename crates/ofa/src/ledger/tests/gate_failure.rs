use super::*;
#[test]
fn a_failed_gate_entry_names_its_first_finding() {
    use crate::ledger::timeline::failure_top;
    let payload = serde_json::json!({
        "gate": "checks", "round": 1, "max_rounds": 3, "findings": 2,
        "top": ["cargo test: boom", "clippy: warn"]
    });
    assert_eq!(failure_top(&payload), ["cargo test: boom", "clippy: warn"]);
    assert!(failure_top(&serde_json::json!({"gate": "checks"})).is_empty());
    let entry = Entry {
        seq: 1,
        repo: Uuid::nil(),
        run: "r".into(),
        at: chrono::Utc::now(),
        kind: TimelineKind::GateFailed,
        actor: "app".into(),
        payload,
    };
    let summary = entry.summary().unwrap();
    assert!(summary.contains("2 findings") && summary.contains("cargo test: boom"));
}
