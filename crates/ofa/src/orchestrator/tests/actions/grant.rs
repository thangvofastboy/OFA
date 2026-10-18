//! Actions run only as a grant allows, and a dispatch records who it was
//! granted to.
use super::*;
use crate::{
    ledger::{LedgerHandle, RepoLedger},
    policy::{Denied, Intent},
};

#[test]
fn a_grant_for_another_intent_is_refused_before_anything_runs() {
    let dir = tempfile::tempdir().unwrap();
    let site = site(dir.path(), "");
    let stop = Action::Stop { run: "r".into() };
    let error = perform(
        &site,
        &grant_for(&stop),
        &Action::Dispatch(Box::new(request())),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(matches!(error, Error::Policy(Denied::Mismatch)));
    assert!(calls(dir.path()).is_empty(), "nothing reached Herdr");
    assert_eq!(stop.intent(), Intent::Stop);
}

#[test]
fn a_dispatch_records_the_company_it_was_granted_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let handle = LedgerHandle::start(path.clone()).unwrap();
    let mut site = site(dir.path(), "");
    site.ledger = Some(RepoLedger::new(handle.clone(), uuid::Uuid::nil()));
    act(
        &site,
        &Action::Dispatch(Box::new(request())),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(handle.flush());
    let run = Store::open(&site.database)
        .unwrap()
        .runs()
        .unwrap()
        .remove(0)
        .id;
    let meta = crate::ledger::Store::open_read(&path)
        .unwrap()
        .unwrap()
        .meta(Some(uuid::Uuid::nil()), &run)
        .unwrap()
        .unwrap();
    assert_eq!(meta.meta.company.as_deref(), Some("default"));
    assert_eq!(meta.meta.member_id, None);
}
