use super::*;
use crate::ledger::{CostFilter, CostSample, Cursor, Tokens, Worktree};

fn sample(key: &str, run: Option<&str>, model: &str, input: u64, cost: i64) -> CostSample {
    CostSample {
        source: "claude",
        dedupe_key: key.into(),
        at: chrono::Utc::now(),
        model: model.into(),
        cwd: Some("/wt/a".into()),
        host: None,
        repo: run.map(|_| repo()),
        run: run.map(str::to_owned),
        tokens: Tokens {
            input,
            ..Tokens::default()
        },
        cost_micro_usd: cost,
    }
}

#[test]
fn a_sample_seen_again_keeps_its_larger_counts_and_is_not_added_twice() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let cursor = Cursor {
        offset: 42,
        modified_at: Some(7),
        state: Some("{}".into()),
    };
    let added = store
        .record_scan(
            &[
                sample("k1", Some("r1"), "m", 10, 100),
                sample("k1", Some("r1"), "m", 30, 300),
            ],
            &[("/t.jsonl".into(), cursor.clone())],
        )
        .unwrap();
    assert_eq!(added, 1);
    assert_eq!(
        store
            .record_scan(&[sample("k1", Some("r1"), "m", 20, 200)], &[])
            .unwrap(),
        0
    );
    let totals = store.cost_totals(&CostFilter::default()).unwrap();
    assert_eq!(
        (totals.samples, totals.tokens.input, totals.cost_micro_usd),
        (1, 30, 300)
    );
    assert_eq!(store.cursors().unwrap().get("/t.jsonl"), Some(&cursor));
}

#[test]
fn sums_filter_by_run_repository_and_time_and_group_by_model_and_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let mut old = sample("k0", Some("r1"), "cheap", 1, 1);
    old.at -= chrono::Duration::days(30);
    store
        .record_scan(
            &[
                old,
                sample("k1", Some("r1"), "dear", 10, 1_000),
                sample("k2", Some("r2"), "cheap", 5, 50),
                sample("k3", None, "cheap", 7, 70),
            ],
            &[],
        )
        .unwrap();
    let run = |run: &str| CostFilter {
        run: Some(run.into()),
        ..CostFilter::default()
    };
    assert_eq!(store.cost_totals(&run("r1")).unwrap().cost_micro_usd, 1_001);
    assert_eq!(store.cost_totals(&run("")).unwrap().cost_micro_usd, 70);
    let in_repo = CostFilter {
        repo: Some(repo()),
        ..CostFilter::default()
    };
    assert_eq!(store.cost_totals(&in_repo).unwrap().samples, 3);
    let recent = CostFilter {
        since: Some(chrono::Utc::now() - chrono::Duration::days(1)),
        ..CostFilter::default()
    };
    assert_eq!(store.cost_totals(&recent).unwrap().cost_micro_usd, 1_120);

    let models = store.cost_by_model(&CostFilter::default(), 10).unwrap();
    let names: Vec<_> = models.iter().map(|m| m.model.as_str()).collect();
    assert_eq!(names, ["dear", "cheap"]);
    assert_eq!(models[1].totals.samples, 3);

    let runs = store.cost_by_run(&CostFilter::default(), 10).unwrap();
    let found: Vec<_> = runs
        .iter()
        .map(|r| (r.repo, r.run.as_deref(), r.totals.cost_micro_usd))
        .collect();
    assert_eq!(
        found,
        [
            (Some(repo()), Some("r1"), 1_001),
            (None, None, 70),
            (Some(repo()), Some("r2"), 50),
        ]
    );
    assert_eq!(
        store.cost_by_run(&CostFilter::default(), 1).unwrap().len(),
        1
    );
    // Readers see the same through a read-only connection.
    let reader = Store::open_read(&path).unwrap().unwrap();
    assert_eq!(reader.cost_totals(&run("r2")).unwrap().cost_micro_usd, 50);
}

#[test]
fn run_worktrees_are_listed_and_claim_unattributed_samples() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let meta = RunMeta {
        branch: Some("b".into()),
        worktree: Some("/wt/a".into()),
        ..RunMeta::default()
    };
    store.save_meta(repo(), "r1", &meta).unwrap();
    store.save_meta(repo(), "r2", &RunMeta::default()).unwrap();
    // Metadata saved again without a worktree keeps the one it had.
    store
        .save_meta(
            repo(),
            "r1",
            &RunMeta {
                branch: Some("b".into()),
                ..RunMeta::default()
            },
        )
        .unwrap();
    let worktrees = store.worktrees().unwrap();
    assert_eq!(
        worktrees,
        [Worktree {
            repo: repo(),
            run: "r1".into(),
            path: "/wt/a".into()
        }]
    );
    store
        .record_scan(&[sample("k1", None, "m", 1, 1)], &[])
        .unwrap();
    assert_eq!(store.unattributed_cwds(None, 10).unwrap(), ["/wt/a"]);
    assert_eq!(
        store.attribute_cwd(None, "/wt/a", &worktrees[0]).unwrap(),
        1
    );
    assert!(store.unattributed_cwds(None, 10).unwrap().is_empty());
    let meta = store.meta(Some(repo()), "r1").unwrap().unwrap();
    assert_eq!(meta.meta.worktree.as_deref(), Some("/wt/a"));
}

#[test]
fn reading_costs_from_a_missing_ledger_is_zero_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let totals = crate::ledger::handle::read_cost(&path, &CostFilter::default()).unwrap();
    assert_eq!(totals, CostTotals::default());
    assert!(!path.exists());
}

#[test]
fn company_run_costs_sum_each_run_of_the_company_most_expensive_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let meta = |company: &str| RunMeta {
        company: Some(company.into()),
        ..RunMeta::default()
    };
    store.save_meta(repo(), "r1", &meta("shop")).unwrap();
    store.save_meta(repo(), "r2", &meta("shop")).unwrap();
    store.save_meta(repo(), "r3", &meta("other")).unwrap();
    store
        .record_scan(
            &[
                sample("a", Some("r1"), "m", 1, 100),
                sample("b", Some("r1"), "m", 1, 50),
                sample("c", Some("r2"), "m", 1, 400),
                sample("d", Some("r3"), "m", 1, 900),
                sample("e", None, "m", 1, 700),
            ],
            &[],
        )
        .unwrap();
    assert_eq!(
        store.company_run_costs("shop", 10).unwrap(),
        vec![
            (repo(), "r2".to_owned(), 400),
            (repo(), "r1".to_owned(), 150)
        ]
    );
    assert_eq!(store.company_run_costs("shop", 1).unwrap().len(), 1);
    assert!(store.company_run_costs("none", 10).unwrap().is_empty());
}

#[test]
fn company_member_costs_sum_each_member_in_the_period() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let meta = |company: &str, member: Option<&str>| RunMeta {
        company: Some(company.into()),
        member_id: member.map(str::to_owned),
        ..RunMeta::default()
    };
    store
        .save_meta(repo(), "r1", &meta("shop", Some("ada")))
        .unwrap();
    store
        .save_meta(repo(), "r2", &meta("shop", Some("ada")))
        .unwrap();
    store
        .save_meta(repo(), "r3", &meta("shop", Some("bob")))
        .unwrap();
    store.save_meta(repo(), "r4", &meta("shop", None)).unwrap();
    store
        .save_meta(repo(), "r5", &meta("other", Some("ada")))
        .unwrap();
    store
        .record_scan(
            &[
                sample("a", Some("r1"), "m", 10, 100),
                sample("b", Some("r2"), "m", 20, 50),
                sample("c", Some("r3"), "m", 20, 400),
                sample("d", Some("r4"), "m", 20, 700),
                sample("e", Some("r5"), "m", 20, 900),
            ],
            &[],
        )
        .unwrap();
    let since = chrono::Utc::now() - chrono::Duration::days(1);
    let mut found = store.company_member_costs("shop", since).unwrap();
    found.sort();
    assert_eq!(
        found,
        vec![("ada".to_owned(), 150), ("bob".to_owned(), 400)]
    );
    assert!(
        store
            .company_member_costs("none", since)
            .unwrap()
            .is_empty()
    );
    let later = chrono::Utc::now() + chrono::Duration::days(1);
    assert!(
        store
            .company_member_costs("shop", later)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn company_spend_queries_use_the_company_index() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    for sql in [
        "SELECT 1 FROM cost_samples c JOIN run_meta m ON m.repo_uuid = c.repo_uuid AND m.run_id = c.run_id WHERE m.company = 'x' AND c.at >= 0",
        "SELECT m.member_id FROM run_meta m WHERE m.company = 'x' AND m.member_id IS NOT NULL",
    ] {
        let plan: Vec<String> = store
            .connection
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap()
            .query_map([], |row| row.get::<_, String>(3))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(
            plan.iter()
                .any(|step| step.contains("run_meta_company_idx")),
            "{plan:?}"
        );
    }
}
