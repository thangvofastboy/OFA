use super::*;
use crate::{
    autopilot::{Proposal, stop_in},
    company::Company,
    ledger::{NewEntry, NewProposal, TimelineKind},
};
use chrono::TimeZone;

fn shop() -> Company {
    Company {
        name: "Shop".into(),
        slug: "shop".into(),
        ..Company::default()
    }
}

fn proposal() -> Proposal {
    serde_json::from_value(serde_json::json!({
        "step": {
            "step": "dispatch",
            "repo": "/src/shop",
            "item": "github:github.com:acme%2Fshop:12",
            "member": "ada",
            "persona": "code-reviewer"
        },
        "reason": "#12 is open, unblocked, and labelled ready.",
        "issue": "#12 Fix checkout"
    }))
    .unwrap()
}

fn ledger(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let at = Utc.with_ymd_and_hms(2026, 10, 18, 9, 0, 0).unwrap();
    stop_in(
        &mut store,
        &["shop".to_owned()],
        AutopilotMode::Supervised,
        None,
        at,
    )
    .unwrap();
    let proposal = proposal();
    store
        .queue_proposals(
            "shop",
            &[NewProposal {
                key: proposal.key(),
                proposal: serde_json::to_value(&proposal).unwrap(),
            }],
            at,
        )
        .unwrap();
    let entry = NewEntry::now(
        TimelineKind::AutopilotPlan,
        "user",
        serde_json::json!({ "reason": "Planned 1 proposal(s)" }),
    );
    store
        .append(&crate::autopilot::subject("shop"), &entry, None)
        .unwrap();
    path
}

#[test]
fn status_reads_the_mode_waiting_proposals_and_last_plan() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let output = status_at(&shop(), Some(&path)).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(output.json["mode"], "supervised");
    assert_eq!(output.json["waiting"], 1);
    assert_eq!(output.json["last_plan"]["summary"], "Planned 1 proposal(s)");
    assert!(
        output
            .text
            .contains("autopilot supervised; 1 proposal(s) waiting")
    );
}

#[test]
fn status_without_a_ledger_or_company_is_off() {
    let output = status_at(&Company::implicit(), None).unwrap();
    assert_eq!(output.json["mode"], "off");
    assert_eq!(output.json["waiting"], 0);
    assert!(output.text.contains("no autopilot"));
}

#[test]
fn queue_lists_waiting_proposals_with_their_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let output = queue_at(&shop(), Some(&path)).unwrap();
    assert_eq!(output.status, 0);
    let rows = output.json["proposals"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["status"], "pending");
    assert_eq!(rows[0]["proposal"]["step"]["member"], "ada");
    assert!(output.text.contains("Dispatch · #12 Fix checkout"));
    assert!(
        output
            .text
            .contains("member ada, persona code-reviewer, repo /src/shop")
    );
}

#[test]
fn an_empty_queue_is_nothing_yet() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let mut store = Store::open(&path).unwrap();
    stop_in(
        &mut store,
        &["shop".to_owned()],
        AutopilotMode::Off,
        Some("Emergency stop"),
        Utc::now(),
    )
    .unwrap();
    let output = queue_at(&shop(), Some(&path)).unwrap();
    assert_eq!(output.status, crate::control::client::exit::NOTHING);
    let status = status_at(&shop(), Some(&path)).unwrap();
    assert_eq!(status.json["mode"], "off");
    assert_eq!(status.json["paused_reason"], "Emergency stop");
}
