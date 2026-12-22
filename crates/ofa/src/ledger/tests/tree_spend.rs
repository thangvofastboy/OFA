//! The spend of a set of runs, as a task tree's budget gauge sums it.
use super::*;
use crate::ledger::{CostSample, Tokens};

fn spent(key: &str, repo: Uuid, run: &str, cost: i64) -> CostSample {
    CostSample {
        source: "claude",
        dedupe_key: key.into(),
        at: chrono::Utc::now(),
        model: "m".into(),
        cwd: None,
        host: None,
        repo: Some(repo),
        run: Some(run.into()),
        tokens: Tokens::default(),
        cost_micro_usd: cost,
    }
}

fn runs(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn spend_of_runs_sums_only_the_named_runs_of_the_repository() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let other = Uuid::new_v5(&Uuid::NAMESPACE_URL, b"/work/other/.git");
    store
        .record_scan(
            &[
                spent("k1", repo(), "task-1", 100),
                spent("k2", repo(), "task-1", 20),
                spent("k3", repo(), "task-2", 3),
                spent("k4", repo(), "task-3", 1000),
                spent("k5", other, "task-1", 5000),
            ],
            &[],
        )
        .unwrap();
    assert_eq!(
        store
            .spend_of_runs(repo(), &runs(&["task-1", "task-2"]))
            .unwrap(),
        123
    );
    assert_eq!(store.spend_of_runs(other, &runs(&["task-2"])).unwrap(), 0);
    assert_eq!(store.spend_of_runs(repo(), &[]).unwrap(), 0);
}

#[test]
fn spend_of_runs_counts_every_run_past_one_statement() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let names: Vec<String> = (0..600).map(|n| format!("task-{n}")).collect();
    let samples: Vec<CostSample> = names
        .iter()
        .map(|name| spent(name, repo(), name, 1))
        .collect();
    store.record_scan(&samples, &[]).unwrap();
    assert_eq!(store.spend_of_runs(repo(), &names).unwrap(), 600);
    // The same run named twice still counts once per sample.
    assert_eq!(
        store
            .spend_of_runs(repo(), &runs(&["task-7", "task-7"]))
            .unwrap(),
        1
    );
}
