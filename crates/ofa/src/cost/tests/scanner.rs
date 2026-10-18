use super::*;
use crate::ledger::{CostFilter, NewEntry, RunMeta, Store, Subject, TimelineKind, actor};
use attribute::Repositories;
use pricing::Pricing;
use scan::Source;
use std::path::PathBuf;
use uuid::Uuid;
use worker::{LIMITS, Limits, scan as scan_all, spend_now};

fn repo() -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, b"/work/app/.git")
}

struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
    claude: PathBuf,
    codex: PathBuf,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    Fixture {
        claude: dir.path().join("claude/projects"),
        codex: dir.path().join("codex/sessions"),
        _dir: dir,
        store,
    }
}

impl Fixture {
    fn roots(&self) -> Vec<(Source, PathBuf)> {
        vec![
            (Source::Claude, self.claude.clone()),
            (Source::Codex, self.codex.clone()),
        ]
    }

    fn scan(&mut self, limits: &Limits) -> worker::Scan {
        let roots = self.roots();
        let pricing = Pricing::bundled().unwrap();
        scan_all(
            &mut self.store,
            &roots,
            &pricing,
            &mut Repositories::default(),
            limits,
        )
        .unwrap()
    }

    fn dispatch(&mut self, run: &str, worktree: &str) {
        let meta = RunMeta {
            branch: Some(format!("{run}-branch")),
            worktree: Some(worktree.into()),
            ..RunMeta::default()
        };
        let subject = Subject::Run {
            repo: repo(),
            run: run.into(),
        };
        let entry = NewEntry::now(TimelineKind::Dispatched, actor::USER, serde_json::json!({}));
        self.store.append(&subject, &entry, Some(&meta)).unwrap();
    }

    fn run_cost(&self, run: &str) -> crate::ledger::CostTotals {
        self.store
            .cost_totals(&CostFilter {
                run: Some(run.into()),
                ..CostFilter::default()
            })
            .unwrap()
    }
}

#[test]
fn a_scan_records_prices_and_attributes_once_and_the_next_adds_only_growth() {
    let mut fixture = fixture();
    fixture.dispatch("r1", "/wt/377-icons");
    let sonnet = claude(
        "m1",
        "q1",
        "/wt/377-icons/src",
        "claude-sonnet-4-5",
        [1_000_000, 0, 0, 0],
    );
    write(
        &fixture.claude.join("-wt-377-icons/s1.jsonl"),
        &[sonnet.clone(), sonnet.clone()],
    );
    // A resumed session copies earlier responses into a new transcript.
    write(&fixture.claude.join("-wt-377-icons/s2.jsonl"), &[sonnet]);
    write(
        &fixture.codex.join("2026/10/17/rollout-a.jsonl"),
        &[
            codex_meta("sess", "/elsewhere"),
            codex_context("gpt-5-codex"),
            codex_count([2_000_000, 0, 0], [2_000_000, 0, 0]),
        ],
    );

    let first = fixture.scan(&LIMITS);
    assert_eq!(first.transcripts, 3);
    assert_eq!(first.read, 3);
    assert_eq!(first.added, 2);
    assert!(first.unpriced.is_empty());
    let run = fixture.run_cost("r1");
    assert_eq!(run.samples, 1);
    assert_eq!(run.cost_micro_usd, 3_000_000);
    let unattributed = fixture.run_cost("");
    assert_eq!(unattributed.cost_micro_usd, 2_500_000);

    let again = fixture.scan(&LIMITS);
    assert_eq!((again.read, again.added), (0, 0));

    append(
        &fixture.claude.join("-wt-377-icons/s1.jsonl"),
        &[claude(
            "m2",
            "q2",
            "/wt/377-icons",
            "claude-sonnet-4-5",
            [0, 1_000_000, 0, 0],
        )],
    );
    let grown = fixture.scan(&LIMITS);
    assert_eq!((grown.read, grown.added), (1, 1));
    assert_eq!(fixture.run_cost("r1").cost_micro_usd, 18_000_000);
}

#[test]
fn spend_scanned_before_its_dispatch_was_recorded_joins_the_run_later() {
    let mut fixture = fixture();
    write(
        &fixture.claude.join("p/s.jsonl"),
        &[claude(
            "m1",
            "q1",
            "/wt/late",
            "claude-opus-5-5",
            [10, 10, 0, 0],
        )],
    );
    fixture.scan(&LIMITS);
    assert_eq!(fixture.run_cost("late").samples, 0);
    fixture.dispatch("late", "/wt/late");
    let next = fixture.scan(&LIMITS);
    assert_eq!(next.reattributed, 1);
    assert_eq!(fixture.run_cost("late").samples, 1);
    let runs = fixture
        .store
        .cost_by_run(&CostFilter::default(), 10)
        .unwrap();
    assert_eq!(runs[0].run.as_deref(), Some("late"));
    assert_eq!(runs[0].branch.as_deref(), Some("late-branch"));
}

#[test]
fn a_scan_stops_at_its_byte_budget_and_the_next_carries_on() {
    let mut fixture = fixture();
    for index in 0..4 {
        let id = format!("m{index}");
        write(
            &fixture.claude.join(format!("p/s{index}.jsonl")),
            &[claude(&id, "q", "/w", "claude-opus-5-5", [1, 1, 0, 0])],
        );
    }
    let line = claude("m0", "q", "/w", "claude-opus-5-5", [1, 1, 0, 0]).len() as u64 + 1;
    let limits = Limits {
        per_file: line,
        per_scan: line * 2,
        files: 100,
    };
    let mut total = 0;
    let mut scans = 0;
    while total < 4 && scans < 10 {
        let done = fixture.scan(&limits);
        assert!(done.bytes <= limits.per_scan);
        total += done.added;
        scans += 1;
    }
    assert_eq!(total, 4);
    assert_eq!(scans, 2);
}

#[test]
fn a_model_without_a_price_counts_tokens_but_no_cost() {
    let mut fixture = fixture();
    write(
        &fixture.claude.join("p/s.jsonl"),
        &[claude("m1", "q1", "/w", "mystery-1", [5, 5, 0, 0])],
    );
    let done = fixture.scan(&LIMITS);
    assert_eq!(done.unpriced.into_iter().collect::<Vec<_>>(), ["mystery-1"]);
    let totals = fixture.run_cost("");
    assert_eq!((totals.tokens.total(), totals.cost_micro_usd), (10, 0));
}

#[test]
fn spend_counts_today_and_this_month_in_local_time() {
    let mut fixture = fixture();
    let now = chrono::Local::now();
    let at = |days: i64| (now - chrono::Duration::days(days)).to_utc().to_rfc3339();
    let mut today = claude("m1", "q", "/w", "claude-opus-5-5", [1_000_000, 0, 0, 0]);
    today = today.replace("2026-10-17T08:00:00.000Z", &at(0));
    let mut old = claude("m2", "q", "/w", "claude-opus-5-5", [1_000_000, 0, 0, 0]);
    old = old.replace("2026-10-17T08:00:00.000Z", &at(400));
    write(&fixture.claude.join("p/s.jsonl"), &[today, old]);
    fixture.scan(&LIMITS);
    let spend = spend_now(&fixture.store, now, None).unwrap();
    assert_eq!(spend.today.cost_micro_usd, 4_000_000);
    assert_eq!(spend.month.cost_micro_usd, 4_000_000);
}

#[test]
fn transcript_roots_follow_the_agents_own_variables() {
    let roots = worker::roots();
    assert!(roots.iter().any(|(source, _)| *source == Source::Claude));
    assert!(
        roots
            .iter()
            .any(|(source, path)| *source == Source::Codex && path.ends_with("sessions"))
    );
}
