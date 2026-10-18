use super::*;

#[test]
fn recorded_entries_reach_the_file_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/ledger.sqlite3");
    let handle = LedgerHandle::start(path.clone()).unwrap();
    let ledger = RepoLedger::new(handle.clone(), repo());
    ledger.dispatched(
        "r1",
        RunMeta {
            branch: Some("377-icons".into()),
            ..RunMeta::default()
        },
        entry(TimelineKind::Dispatched),
    );
    ledger.record("r1", entry(TimelineKind::Prompted));
    handle.record(
        Subject::Branch {
            repo: repo(),
            branch: "377-icons".into(),
        },
        entry(TimelineKind::Checkpoint),
    );
    assert!(handle.flush());
    let entries = read_timeline(&path, &query("r1")).unwrap();
    assert_eq!(
        kinds(&entries),
        [
            TimelineKind::Dispatched,
            TimelineKind::Prompted,
            TimelineKind::Checkpoint
        ]
    );
    assert_eq!(handle.dropped(), 0);
}

#[test]
fn a_ledger_that_cannot_open_drops_writes_without_blocking() {
    let dir = tempfile::tempdir().unwrap();
    // A directory where the file should be: opening fails on the worker.
    let path = dir.path().join("ledger.sqlite3");
    std::fs::create_dir(&path).unwrap();
    let handle = LedgerHandle::start(path.clone()).unwrap();
    handle.record(run("r1"), entry(TimelineKind::Dispatched));
    assert!(handle.flush());
    assert!(read_timeline(&path, &query("r1")).is_err());
}

#[gpui::test]
async fn reads_run_on_the_background_executor(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let handle = LedgerHandle::start(path).unwrap();
    handle.record(run("r1"), entry(TimelineKind::Stopped));
    assert!(handle.flush());
    let task = cx.update(|cx| handle.timeline(query("r1"), cx));
    let entries = task.await.unwrap();
    assert_eq!(kinds(&entries), [TimelineKind::Stopped]);
}
