use super::*;
use crate::ledger::{NewEntry, RunMeta, Subject, actor};

fn repo() -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, b"/work/app/.git")
}

fn ledger(dir: &Path, gates: &[(TimelineKind, serde_json::Value)]) -> std::path::PathBuf {
    let path = dir.join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let run = Subject::Run {
        repo: repo(),
        run: "r1".into(),
    };
    let meta = RunMeta {
        branch: Some("fix-cart".into()),
        ..RunMeta::default()
    };
    let dispatched = NewEntry::now(
        TimelineKind::Dispatched,
        actor::USER,
        serde_json::json!({"branch": "fix-cart"}),
    );
    store.append(&run, &dispatched, Some(&meta)).unwrap();
    for (kind, payload) in gates {
        let entry = NewEntry::now(*kind, actor::USER, payload.clone());
        store.append(&run, &entry, None).unwrap();
    }
    path
}

#[test]
fn status_reads_each_gate_from_the_timeline() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(
        dir.path(),
        &[
            (
                TimelineKind::GateStarted,
                serde_json::json!({"gate": "e2e", "round": 1, "max_rounds": 3}),
            ),
            (
                TimelineKind::GatePassed,
                serde_json::json!({"gate": "e2e", "round": 1, "max_rounds": 3, "flaky": 1}),
            ),
            (
                TimelineKind::GateFailed,
                serde_json::json!({"gate": "review", "round": 3, "max_rounds": 3, "findings": 2}),
            ),
        ],
    );
    let output = read(&path, "r1", Some(repo())).unwrap();
    assert_eq!(output.status, 0);
    assert!(output.text.starts_with("run r1  branch fix-cart"));
    assert!(output.text.contains("e2e     passed (round 1, 1 flaky)"));
    assert!(
        output
            .text
            .contains("review  failed (round 3 of 3, 2 findings)")
    );
    let gates = &output.json["gates"];
    assert_eq!(gates["e2e"]["state"], "passed");
    assert_eq!(gates["review"]["findings"], 2);
}

#[test]
fn a_run_without_gate_entries_is_nothing_yet() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path(), &[]);
    let output = read(&path, "r1", None).unwrap();
    assert_eq!(output.status, crate::control::client::exit::NOTHING);
    assert_eq!(output.json["gates"]["e2e"]["state"], "pending");
    // No ledger yet is nothing too, not an error.
    let output = read(&dir.path().join("none.sqlite3"), "r1", None).unwrap();
    assert_eq!(output.status, crate::control::client::exit::NOTHING);
}
