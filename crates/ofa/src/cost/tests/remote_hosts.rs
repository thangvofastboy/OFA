use super::*;
#[cfg(unix)]
use crate::ledger::HostScope;
use crate::ledger::{CostFilter, NewEntry, RunMeta, Store, Subject, TimelineKind, actor};
use herdr_client::ScriptLimits;
use pricing::Pricing;
use remote::{REMOTE_LIMITS, RemoteLimits};
use std::{path::PathBuf, sync::atomic::AtomicBool, time::Duration};
use uuid::Uuid;

fn repo() -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, b"ssh://box/src/app/.git")
}

struct Fixture {
    #[cfg_attr(not(unix), allow(dead_code))] // read by the unix tests; holds the directory open
    dir: tempfile::TempDir,
    store: Store,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    std::fs::create_dir(dir.path().join("home")).unwrap();
    Fixture { dir, store }
}

impl Fixture {
    #[cfg_attr(not(unix), allow(dead_code))] // used by unix-only tests
    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn dispatch(&mut self, run: &str, host: Option<&str>, worktree: &str) {
        let meta = RunMeta {
            host: host.map(str::to_owned),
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

    /// Scans `box` by running its scripts on this machine in the
    /// fixture's home.
    #[cfg_attr(not(unix), allow(dead_code))] // used by unix-only tests
    fn scan(&mut self, limits: &RemoteLimits) -> remote::HostScan {
        let home = self.home();
        let mut local = crate::teleport::Host::new(&herdr_client::ConnectTarget::Local).unwrap();
        local.env = vec![
            ("HOME".into(), home.to_string_lossy().into_owned()),
            ("CLAUDE_CONFIG_DIR".into(), String::new()),
            ("CODEX_HOME".into(), String::new()),
        ];
        let mut run = |host: &str, body: &str, limits: ScriptLimits, cancelled: &AtomicBool| {
            assert_eq!(host, "box");
            local.capture_bounded(body, limits, cancelled)
        };
        let pricing = Pricing::bundled().unwrap();
        remote::scan_host(&mut self.store, "box", &pricing, limits, &mut run).unwrap()
    }

    #[cfg_attr(not(unix), allow(dead_code))] // used by unix-only tests
    fn total(&self, filter: CostFilter) -> crate::ledger::CostTotals {
        self.store.cost_totals(&filter).unwrap()
    }
}

#[cfg(unix)]
#[test]
fn a_remote_hosts_transcripts_are_read_incrementally_and_kept_apart() {
    let mut fixture = fixture();
    // The same path on this machine belongs to another run: only the
    // remote run may claim what the remote host's transcripts hold.
    fixture.dispatch("remote-run", Some("box"), "/srv/wt");
    fixture.dispatch("local-run", None, "/srv/wt");
    let claude_file = fixture.home().join(".claude/projects/-srv-wt/s1.jsonl");
    write(
        &claude_file,
        &[claude(
            "m1",
            "q1",
            "/srv/wt/sub",
            "claude-sonnet-4-5",
            [1000, 200, 0, 0],
        )],
    );
    let codex_file = fixture
        .home()
        .join(".codex/sessions/2026/10/17/rollout-a.jsonl");
    write(
        &codex_file,
        &[
            codex_meta("c1", "/elsewhere"),
            codex_count([500, 100, 50], [500, 100, 50]),
        ],
    );
    let done = fixture.scan(&REMOTE_LIMITS);
    assert_eq!((done.listed, done.read, done.added), (2, 2, 2), "{done:?}");
    let remote_run = fixture.total(CostFilter {
        run: Some("remote-run".into()),
        ..CostFilter::default()
    });
    assert_eq!(remote_run.samples, 1);
    assert_eq!(
        fixture
            .total(CostFilter {
                run: Some("local-run".into()),
                ..CostFilter::default()
            })
            .samples,
        0
    );
    assert_eq!(
        fixture
            .total(CostFilter {
                host: Some(HostScope::Remote("box".into())),
                ..CostFilter::default()
            })
            .samples,
        2
    );
    assert_eq!(
        fixture
            .total(CostFilter {
                host: Some(HostScope::Local),
                ..CostFilter::default()
            })
            .samples,
        0
    );
    let cursors = fixture.store.cursors().unwrap();
    assert!(cursors.contains_key(&format!("ssh:box:{}", claude_file.display())));
    let runs = fixture
        .store
        .cost_by_run(&CostFilter::default(), 10)
        .unwrap();
    assert!(runs.iter().all(|run| run.host.as_deref() == Some("box")));

    let again = fixture.scan(&REMOTE_LIMITS);
    assert_eq!((again.read, again.added), (0, 0), "{again:?}");
    append(
        &claude_file,
        &[claude(
            "m2",
            "q2",
            "/srv/wt",
            "claude-sonnet-4-5",
            [10, 20, 0, 0],
        )],
    );
    let grown = fixture.scan(&REMOTE_LIMITS);
    assert_eq!((grown.read, grown.added), (1, 1), "{grown:?}");
}

#[cfg(unix)]
#[test]
fn a_host_is_read_a_bounded_slice_per_tick() {
    let mut fixture = fixture();
    fixture.dispatch("remote-run", Some("box"), "/srv/wt");
    let lines: Vec<String> = (0..40)
        .map(|n| {
            claude(
                &format!("m{n:02}"),
                "q",
                "/srv/wt",
                "claude-sonnet-4-5",
                [10, 10, 0, 0],
            )
        })
        .collect();
    let line = lines[0].len() as u64 + 1;
    write(&fixture.home().join(".claude/projects/p/s.jsonl"), &lines);
    let limits = RemoteLimits {
        per_file: line * 10 + 5,
        per_host: line * 10 + 5,
        ..REMOTE_LIMITS
    };
    let first = fixture.scan(&limits);
    assert_eq!(first.added, 10, "{first:?}");
    let second = fixture.scan(&limits);
    assert_eq!(second.added, 10, "{second:?}");
}

#[test]
fn hosts_take_turns_and_only_recent_runs_count() {
    let mut fixture = fixture();
    fixture.dispatch("a", Some("alpha"), "/a");
    fixture.dispatch("b", Some("beta"), "/b");
    fixture.dispatch("c", None, "/c");
    let limits = RemoteLimits {
        hosts: 1,
        ..REMOTE_LIMITS
    };
    let now = chrono::Utc::now();
    let mut rotation = 0;
    let first = remote::due_hosts(&fixture.store, &limits, now, &mut rotation).unwrap();
    let second = remote::due_hosts(&fixture.store, &limits, now, &mut rotation).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert_ne!(first, second);
    let later = now + chrono::Duration::days(30);
    assert!(
        remote::due_hosts(&fixture.store, &limits, later, &mut rotation)
            .unwrap()
            .is_empty()
    );
    // Local worktrees stay local, remote ones stay with their host.
    let local: Vec<String> = fixture
        .store
        .worktrees()
        .unwrap()
        .into_iter()
        .map(|worktree| worktree.run)
        .collect();
    assert_eq!(local, ["c"]);
    assert_eq!(
        fixture.store.worktrees_on(Some("beta")).unwrap()[0].run,
        "b"
    );
}

#[test]
fn a_host_that_hangs_is_stopped_at_its_deadline() {
    let mut fixture = fixture();
    let limits = RemoteLimits {
        timeout: Duration::from_millis(100),
        ..REMOTE_LIMITS
    };
    let mut run = |_: &str, _: &str, _: ScriptLimits, cancelled: &AtomicBool| {
        let started = std::time::Instant::now();
        while !cancelled.load(std::sync::atomic::Ordering::Acquire) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "never cancelled"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(herdr_client::Error::ScriptCancelled)
    };
    let pricing = Pricing::bundled().unwrap();
    let failed = remote::scan_host(&mut fixture.store, "box", &pricing, &limits, &mut run);
    assert!(
        matches!(&failed, Err(Error::Remote { host, .. }) if host == "box"),
        "{failed:?}"
    );
}

#[test]
fn listings_and_reads_are_parsed_strictly() {
    let listing = b"claude 120 1700000000 /h/.claude/projects/p/a b.jsonl\n\
codex 7 1700000001 /h/.codex/sessions/x.jsonl\n\
other 1 1 /x.jsonl\n\
claude nope 1 /y.jsonl\n\
claude 1 1 relative.jsonl\n";
    let found = remote::parse_listing(listing, 10);
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[0].path,
        PathBuf::from("/h/.claude/projects/p/a b.jsonl")
    );
    assert_eq!(found[0].modified, Some(1_700_000_000_000));
    assert_eq!(remote::parse_listing(listing, 1).len(), 1);

    let wanted = |path: &str, limit: u64| remote::Wanted {
        transcript: scan::Transcript {
            source: scan::Source::Claude,
            path: path.into(),
            len: 10,
            modified: None,
        },
        key: String::new(),
        start: 0,
        state: scan::LineState::default(),
        limit,
    };
    let reads = [wanted("/a", 4), wanted("/b'q", 4)];
    let script = remote::read_script(&reads);
    assert!(script.contains("chunk '/b'\\''q' 1 4 1"));
    let output = b"OFA-CHUNK 0 3\nab\nOFA-CHUNK 1 0\n";
    let chunks = remote::parse_chunks(output, &reads).unwrap();
    assert_eq!(chunks, [&b"ab\n"[..], &b""[..]]);
    for bad in [
        &b"OFA-CHUNK 0 3\nab\n"[..],
        b"OFA-CHUNK 0 5\nabcde\nOFA-CHUNK 1 0\n",
        b"OFA-CHUNK 1 3\nab\nOFA-CHUNK 0 0\n",
        b"OFA-CHUNK 0 3\nab\nOFA-CHUNK 1 0\ntrailing",
        b"junk",
    ] {
        assert!(remote::parse_chunks(bad, &reads).is_none(), "{bad:?}");
    }
}
