use super::*;
use crate::ledger::{LedgerHandle, Query, RepoLedger, TimelineKind, read_timeline};

fn timeline(path: &Path, run: &str) -> Vec<crate::ledger::Entry> {
    let query = Query {
        repo: Some(uuid::Uuid::nil()),
        run: run.into(),
        after: None,
        limit: 50,
    };
    read_timeline(path, &query).unwrap()
}

#[test]
fn dispatch_send_and_stop_are_recorded_in_the_run_timeline() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let handle = LedgerHandle::start(path.clone()).unwrap();
    let mut site = site(dir.path(), "");
    site.ledger = Some(RepoLedger::new(handle.clone(), uuid::Uuid::nil()));
    let cancelled = AtomicBool::new(false);
    perform(&site, &Action::Dispatch(Box::new(request())), &cancelled).unwrap();
    let run = Store::open(&site.database)
        .unwrap()
        .runs()
        .unwrap()
        .remove(0)
        .id;
    let text = "y".repeat(500);
    perform(
        &site,
        &Action::Send {
            run: run.clone(),
            text,
        },
        &cancelled,
    )
    .unwrap();
    perform(&site, &Action::Stop { run: run.clone() }, &cancelled).unwrap();
    assert!(handle.flush());

    let entries = timeline(&path, &run);
    let kinds: Vec<_> = entries.iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        [
            TimelineKind::Dispatched,
            TimelineKind::Prompted,
            TimelineKind::Stopped
        ]
    );
    assert_eq!(entries[0].payload["branch"], "377-icons");
    assert_eq!(entries[0].payload["agent"], "claude");
    assert!(entries[1].payload["text"].as_str().unwrap().chars().count() <= 201);
    let meta = crate::ledger::Store::open_read(&path)
        .unwrap()
        .unwrap()
        .meta(Some(uuid::Uuid::nil()), &run)
        .unwrap()
        .unwrap();
    assert_eq!(meta.meta.branch.as_deref(), Some("377-icons"));
    // A local run's checkout, which cost attribution matches transcripts to.
    assert_eq!(meta.meta.worktree.as_deref(), Some("/tmp/wt/377-icons"));
}

#[test]
fn a_dispatch_that_fails_records_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let handle = LedgerHandle::start(path.clone()).unwrap();
    let mut site = site(dir.path(), "agent start");
    site.ledger = Some(RepoLedger::new(handle.clone(), uuid::Uuid::nil()));
    perform(
        &site,
        &Action::Dispatch(Box::new(request())),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(handle.flush());
    let run = Store::open(&site.database)
        .unwrap()
        .runs()
        .unwrap()
        .remove(0)
        .id;
    assert!(timeline(&path, &run).is_empty());
}
