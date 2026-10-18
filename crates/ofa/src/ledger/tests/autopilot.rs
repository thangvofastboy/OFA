use super::*;
use chrono::{Duration, TimeZone, Utc};
use rusqlite::Connection;

fn open() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    (dir, store)
}

fn at(minute: u32) -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 2, 9, minute, 0).unwrap()
}

fn proposal(key: &str) -> NewProposal {
    NewProposal {
        key: key.into(),
        proposal: serde_json::json!({ "kind": "mark_ready", "run": key }),
    }
}

#[test]
fn a_version_two_ledger_migrates_keeping_its_autopilot_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    {
        let connection = Connection::open(&path).unwrap();
        for step in &super::super::migrate::STEPS[..2] {
            connection.execute_batch(step).unwrap();
        }
        connection.pragma_update(None, "user_version", 2).unwrap();
        connection
            .execute(
                "INSERT INTO autopilot_state (company, enabled, updated_at) VALUES ('shop', 0, 1)",
                [],
            )
            .unwrap();
    }
    let mut store = Store::open(&path).unwrap();
    let row = store.autopilot_mode("shop").unwrap().unwrap();
    assert_eq!(row.mode, "off");
    store
        .queue_proposals("shop", &[proposal("ready:a")], at(0))
        .unwrap();
    assert_eq!(
        store
            .proposals("shop", &[ProposalStatus::Pending], 10)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn modes_are_stored_per_company() {
    let (_dir, mut store) = open();
    assert!(store.autopilot_mode("shop").unwrap().is_none());
    store
        .set_autopilot_mode("shop", "supervised", true, None, at(0))
        .unwrap();
    store
        .set_autopilot_mode("lab", "off", false, Some("emergency stop"), at(1))
        .unwrap();
    store
        .set_autopilot_mode("shop", "off", false, None, at(2))
        .unwrap();
    let modes = store.autopilot_modes().unwrap();
    assert_eq!(modes.len(), 2);
    assert_eq!(modes[0].company, "lab");
    assert_eq!(modes[0].paused_reason.as_deref(), Some("emergency stop"));
    assert_eq!(modes[1].mode, "off");
}

#[test]
fn a_waiting_key_is_queued_once() {
    let (_dir, mut store) = open();
    let queued = store
        .queue_proposals(
            "shop",
            &[proposal("a"), proposal("b"), proposal("a")],
            at(0),
        )
        .unwrap();
    assert_eq!(queued, 2);
    assert_eq!(
        store
            .queue_proposals("shop", &[proposal("a")], at(1))
            .unwrap(),
        0
    );
    // Another company's queue is its own.
    assert_eq!(
        store
            .queue_proposals("lab", &[proposal("a")], at(1))
            .unwrap(),
        1
    );
    let pending = store
        .proposals("shop", &[ProposalStatus::Pending], 10)
        .unwrap();
    assert_eq!(
        pending.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(),
        ["b", "a"]
    );
    assert_eq!(pending[0].proposal["kind"], "mark_ready");
}

#[test]
fn the_queue_is_bounded() {
    let (_dir, mut store) = open();
    let many: Vec<NewProposal> = (0..MAX_PENDING + 5)
        .map(|n| proposal(&n.to_string()))
        .collect();
    assert_eq!(
        store.queue_proposals("shop", &many, at(0)).unwrap(),
        MAX_PENDING
    );
    let big = NewProposal {
        key: "big".into(),
        proposal: serde_json::json!({ "text": "x".repeat(MAX_PROPOSAL_BYTES) }),
    };
    assert!(matches!(
        store.queue_proposals("shop", &[big], at(1)),
        Err(Error::PayloadTooLarge { .. })
    ));
}

#[test]
fn a_proposal_is_decided_once() {
    let (_dir, mut store) = open();
    store
        .queue_proposals("shop", &[proposal("a")], at(0))
        .unwrap();
    let id = store.proposals("shop", &ProposalStatus::ALL, 1).unwrap()[0].id;
    assert!(
        !store
            .decide_proposal("lab", id, ProposalStatus::Approved, None, at(1))
            .unwrap()
    );
    assert!(
        store
            .decide_proposal("shop", id, ProposalStatus::Approved, None, at(1))
            .unwrap()
    );
    assert!(
        !store
            .decide_proposal("shop", id, ProposalStatus::Rejected, None, at(2))
            .unwrap()
    );
    store
        .settle_proposal("shop", id, ProposalStatus::Failed, "Denied")
        .unwrap();
    let stored = &store.proposals("shop", &ProposalStatus::ALL, 1).unwrap()[0];
    assert_eq!(stored.status, ProposalStatus::Failed);
    assert_eq!(stored.outcome.as_deref(), Some("Denied"));
    assert_eq!(stored.decided_at, Some(at(1)));
    // A decided key may be queued again; the planner decides when.
    assert_eq!(
        store
            .queue_proposals("shop", &[proposal("a")], at(3))
            .unwrap(),
        1
    );
}

#[test]
fn decisions_since_a_time_name_their_keys() {
    let (_dir, mut store) = open();
    store
        .queue_proposals("shop", &[proposal("old"), proposal("new")], at(0))
        .unwrap();
    for stored in store.proposals("shop", &ProposalStatus::ALL, 10).unwrap() {
        let when = if stored.key == "old" { at(1) } else { at(30) };
        store
            .decide_proposal("shop", stored.id, ProposalStatus::Rejected, None, when)
            .unwrap();
    }
    let decided = store
        .decided_since("shop", at(30) - Duration::minutes(5))
        .unwrap();
    assert_eq!(decided, [("new".to_owned(), ProposalStatus::Rejected)]);
}

#[test]
fn expiring_takes_named_or_every_waiting_proposal() {
    let (_dir, mut store) = open();
    store
        .queue_proposals(
            "shop",
            &[proposal("a"), proposal("b"), proposal("c")],
            at(0),
        )
        .unwrap();
    assert_eq!(
        store
            .expire_proposals("shop", Some(&["b".to_owned()]), "Changed", at(1))
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .expire_proposals("shop", None, "Emergency stop", at(2))
            .unwrap(),
        2
    );
    assert!(
        store
            .proposals("shop", &[ProposalStatus::Pending], 10)
            .unwrap()
            .is_empty()
    );
    let expired = store
        .proposals("shop", &[ProposalStatus::Expired], 10)
        .unwrap();
    assert_eq!(expired.len(), 3);
}

#[test]
fn statuses_keep_their_stored_names() {
    for status in ProposalStatus::ALL {
        assert_eq!(ProposalStatus::parse(status.as_str()), Some(status));
    }
    assert_eq!(ProposalStatus::parse("later"), None);
}
