#![allow(clippy::unwrap_used)]
use super::*;
use crate::ledger::{CostSample, RunMeta, Tokens};

fn repo() -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, b"/work/app/.git")
}

fn ledger(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let meta = RunMeta {
        branch: Some("377-icons".into()),
        ..RunMeta::default()
    };
    store.save_meta(repo(), "r1", &meta).unwrap();
    let sample = |key: &str, run: Option<&str>, model: &str, cost: i64, days: i64| CostSample {
        source: "claude",
        dedupe_key: key.into(),
        at: Utc::now() - chrono::Duration::days(days),
        model: model.into(),
        cwd: None,
        host: None,
        repo: Some(repo()),
        run: run.map(str::to_owned),
        tokens: Tokens {
            input: 1_500,
            output: 500,
            ..Tokens::default()
        },
        cost_micro_usd: cost,
    };
    store
        .record_scan(
            &[
                sample("k1", Some("r1"), "claude-sonnet-4-5", 1_250_000, 0),
                sample("k2", None, "gpt-5-codex", 500_000, 0),
                sample("k3", Some("r1"), "claude-sonnet-4-5", 9_000_000, 90),
            ],
            &[],
        )
        .unwrap();
    path
}

#[test]
fn spend_prints_totals_models_and_runs() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let output = read(&path, None, None, None).unwrap();
    assert_eq!(output.status, 0);
    assert!(output.text.starts_with("Estimated spend"));
    assert!(output.text.contains("$10.75"));
    assert!(output.text.contains("claude-sonnet-4-5"));
    assert!(output.text.contains("377-icons"));
    assert!(output.text.contains("unattributed"));
    let json = &output.json;
    assert_eq!(json["estimate"], true);
    assert_eq!(json["total"]["cost_micro_usd"], 10_750_000);
    assert_eq!(json["total"]["tokens"]["input"], 4_500);
    assert_eq!(json["total_usd"], 10.75);
    assert_eq!(json["models"][0]["model"], "claude-sonnet-4-5");
    assert_eq!(json["runs"][0]["run"], "r1");
    assert_eq!(json["runs"][0]["branch"], "377-icons");
    assert_eq!(json["runs"][1]["run"], serde_json::Value::Null);
}

#[test]
fn a_run_and_a_start_date_narrow_the_sum() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let since = (Local::now() - chrono::Duration::days(7)).date_naive();
    let output = read(&path, Some("r1"), Some(repo()), Some(since)).unwrap();
    assert_eq!(output.json["total"]["cost_micro_usd"], 1_250_000);
    assert_eq!(output.json["run"], "r1");
    assert_eq!(output.json["since"], since.to_string());
    assert!(output.text.contains("run r1"));
    assert!(!output.text.contains("\nruns"));
}

#[test]
fn nothing_recorded_exits_4() {
    let dir = tempfile::tempdir().unwrap();
    let missing = read(&dir.path().join("ledger.sqlite3"), None, None, None).unwrap();
    assert_eq!(missing.status, 4);
    let path = ledger(dir.path());
    let other = read(&path, Some("nobody"), None, None).unwrap();
    assert_eq!(other.status, 4);
    assert_eq!(other.json["total"]["samples"], 0);
}
