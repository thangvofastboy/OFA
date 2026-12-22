//! The stop's re-check of a row offered because its task ended: the ledger
//! is read again, and a task active on that worktree again refuses it.
use super::ledger::root;
use super::*;
use crate::ledger::{Store, TaskState};

#[test]
fn a_task_active_again_on_the_worktree_refuses_the_stop() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let ledger = temp.path().join("ledger.sqlite3");
    let paths = Paths {
        home: Some(PathBuf::from("/home/u")),
        ledger: Some(ledger.clone()),
        ..Paths::default()
    };
    let unit = units(&[in_project(container(1, "app"), "stack", "/w/done/stack")]).remove(0);
    let offered = RunningUnit {
        folder: None,
        policy: RunningPolicy::default(),
        samples: Vec::new(),
        unit: unit.clone(),
        uptime: None,
        why: vec![Why::TaskEnded],
    };
    let now = time("2026-12-02T00:00:00Z");
    let mut store = Store::open(&ledger).unwrap();
    root(&mut store, "/w/done", TaskState::Done);
    drop(store);
    assert!(still_offered(&offered, &unit, &paths, now, None));
    let mut store = Store::open(&ledger).unwrap();
    root(&mut store, "/w/done", TaskState::Running);
    drop(store);
    assert!(!still_offered(&offered, &unit, &paths, now, None));
}
