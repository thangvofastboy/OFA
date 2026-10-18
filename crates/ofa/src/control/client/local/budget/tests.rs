#![allow(clippy::unwrap_used)]
use super::*;
use crate::ledger::{CostSample, NewEntry, RunMeta, Store, Subject, TimelineKind, Tokens};
use chrono::TimeZone;
use uuid::Uuid;

fn since() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 1, 0, 0, 0).unwrap()
}

/// Runs of `shop` and `other`, each with spend before and after `since`.
fn ledger(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let repo = Uuid::from_u128(1);
    let mut samples = Vec::new();
    for (run, company) in [("a", "shop"), ("b", "other")] {
        let meta = RunMeta {
            company: Some(company.into()),
            ..RunMeta::default()
        };
        let entry = NewEntry::now(TimelineKind::Dispatched, "user", serde_json::json!({}));
        let subject = Subject::Run {
            repo,
            run: run.into(),
        };
        store.append(&subject, &entry, Some(&meta)).unwrap();
        for (key, at, micro) in [
            ("old", since() - chrono::Duration::hours(1), 9_000_000),
            ("new", since() + chrono::Duration::hours(1), 60_000_000),
        ] {
            samples.push(CostSample {
                source: "test",
                dedupe_key: format!("{run}-{key}"),
                at,
                model: "opus".into(),
                cwd: None,
                host: None,
                repo: Some(repo),
                run: Some(run.into()),
                tokens: Tokens::default(),
                cost_micro_usd: micro,
            });
        }
    }
    store.record_scan(&samples, &[]).unwrap();
    path
}

fn shop(soft: Option<f64>, hard: Option<f64>) -> Company {
    let mut company = Company {
        name: "Shop".into(),
        slug: "shop".into(),
        ..Company::default()
    };
    company.budgets.soft_usd = soft;
    company.budgets.hard_usd = hard;
    company
}

#[test]
fn spend_counts_only_the_company_s_runs_in_the_period() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let output = status(&path, &shop(Some(50.), Some(100.)), since()).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(output.json["spend_usd"], 60.0);
    assert_eq!(output.json["state"], "over_soft");
    assert_eq!(output.json["company"], "shop");
    assert_eq!(output.json["period"], "month");
    let output = status(&path, &shop(Some(50.), Some(60.)), since()).unwrap();
    assert_eq!(output.json["state"], "over_hard");
    let output = status(&path, &shop(Some(70.), None), since()).unwrap();
    assert_eq!(output.json["state"], "within");
}

#[test]
fn a_company_without_budgets_or_a_ledger_reports_nothing_to_measure() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let output = status(&path, &shop(None, None), since()).unwrap();
    assert_eq!(output.status, crate::control::client::exit::NOTHING);
    assert_eq!(output.json["state"], "unknown");
    let missing = dir.path().join("missing.sqlite3");
    let output = status(&missing, &shop(Some(1.), None), since()).unwrap();
    assert_eq!(output.json["spend_usd"], 0.0);
    assert_eq!(output.json["state"], "within");
}
