use super::*;
use crate::ledger::{LedgerHandle, Query, RepoLedger, TimelineKind, read_timeline};

#[test]
fn a_fix_task_needs_its_own_grant_and_is_recorded_once_typed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let handle = LedgerHandle::start(path.clone()).unwrap();
    let mut site = site(dir.path(), "");
    site.ledger = Some(RepoLedger::new(handle.clone(), uuid::Uuid::nil()));
    let cancelled = AtomicBool::new(false);
    act(&site, &Action::Dispatch(Box::new(request())), &cancelled).unwrap();
    let run = Store::open(&site.database)
        .unwrap()
        .runs()
        .unwrap()
        .remove(0)
        .id;
    let fix = Action::FixTask {
        run: run.clone(),
        text: "Fix the cart".into(),
        entry: serde_json::json!({ "gate": "e2e", "round": 1, "findings": 2 }),
    };
    assert_eq!(fix.intent(), crate::policy::Intent::CreateFixTask);
    assert_eq!(fix.run(), Some(run.as_str()));
    // A grant to send a prompt does not cover a fix task.
    let send = Action::Send {
        run: run.clone(),
        text: "hi".into(),
    };
    assert!(matches!(
        perform(&site, &grant_for(&send), &fix, &cancelled),
        Err(Error::Policy(crate::policy::Denied::Mismatch))
    ));
    assert_eq!(act(&site, &fix, &cancelled).unwrap(), "Fix task sent");
    assert!(handle.flush());
    let query = Query {
        repo: Some(uuid::Uuid::nil()),
        run,
        after: None,
        limit: 50,
    };
    let entries = read_timeline(&path, &query).unwrap();
    let last = entries.last().unwrap();
    assert_eq!(last.kind, TimelineKind::FixTaskCreated);
    assert_eq!(last.payload["findings"], 2);
}
