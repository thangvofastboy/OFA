#![allow(clippy::unwrap_used)]
use super::*;
use crate::ledger::{CostSample, NewEntry, RunMeta, Store, Subject, TimelineKind, Tokens, actor};
use chrono::Utc;
use uuid::Uuid;

fn repo() -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, b"/work/shop/.git")
}

fn run(id: &str) -> Subject {
    Subject::Run {
        repo: repo(),
        run: id.into(),
    }
}

fn meta(company: &str, member: &str) -> RunMeta {
    RunMeta {
        company: Some(company.into()),
        member_id: Some(member.into()),
        ..RunMeta::default()
    }
}

fn spent(key: &str, run: &str, micro: i64) -> CostSample {
    CostSample {
        source: "claude",
        dedupe_key: key.into(),
        at: Utc::now(),
        model: "m".into(),
        cwd: None,
        host: None,
        repo: Some(repo()),
        run: Some(run.into()),
        tokens: Tokens::default(),
        cost_micro_usd: micro,
    }
}

fn entry(kind: TimelineKind) -> NewEntry {
    NewEntry::now(kind, actor::APP, serde_json::json!({}))
}

fn ledger(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    store
        .append(
            &run("r1"),
            &entry(TimelineKind::Dispatched),
            Some(&meta("shop", "ada")),
        )
        .unwrap();
    store
        .append(&run("r1"), &entry(TimelineKind::Merged), None)
        .unwrap();
    store
        .append(
            &run("r2"),
            &entry(TimelineKind::Dispatched),
            Some(&meta("shop", "bob")),
        )
        .unwrap();
    store
        .append(
            &run("r3"),
            &entry(TimelineKind::Dispatched),
            Some(&meta("other", "cy")),
        )
        .unwrap();
    store
        .record_scan(
            &[
                spent("a", "r1", 1_500_000),
                spent("b", "r2", 500_000),
                spent("c", "r3", 9_000_000),
            ],
            &[],
        )
        .unwrap();
    path
}

#[test]
fn the_digest_counts_one_companys_spend_activity_and_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let output = read(&path, "shop", "Shop", Local::now().date_naive()).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(output.json["spend_usd"], 2.0);
    assert_eq!(output.json["members"][0]["member"], "ada");
    assert_eq!(output.json["members"][1]["member"], "bob");
    let activity = output.json["activity"].as_array().unwrap();
    let count = |kind: &str| {
        activity
            .iter()
            .find(|row| row["kind"] == kind)
            .map(|row| row["count"].as_i64().unwrap())
    };
    assert_eq!(count("dispatched"), Some(2));
    assert_eq!(count("merged"), Some(1));
    assert_eq!(output.json["waiting"], 0);
    assert!(output.text.contains("Estimated spend: $2.00"));
    assert!(output.text.contains("Activity: dispatched 2, merged 1"));
}

#[test]
fn a_day_in_the_future_or_a_missing_ledger_reads_as_nothing_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let tomorrow = Local::now().date_naive() + chrono::Days::new(2);
    let output = read(&path, "shop", "Shop", tomorrow).unwrap();
    assert!(output.text.contains("No run activity recorded"));
    let missing = read(&dir.path().join("none.sqlite3"), "shop", "Shop", tomorrow).unwrap();
    assert!(missing.text.contains("Waiting for you: 0"));
}
