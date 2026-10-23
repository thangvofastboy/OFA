use super::*;

#[test]
fn forget_drops_the_run_record_without_removing_the_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let site = site(dir.path(), "");
    let cancelled = AtomicBool::new(false);
    act(&site, &Action::Dispatch(Box::new(request())), &cancelled).unwrap();
    let id = Store::open(&site.database)
        .unwrap()
        .runs()
        .unwrap()
        .remove(0)
        .id;

    act(&site, &Action::Forget { run: id }, &cancelled).unwrap();

    let store = Store::open(&site.database).unwrap();
    assert!(store.runs().unwrap().is_empty());
    assert!(store.sessions().unwrap().is_empty());
    assert!(
        !calls(dir.path())
            .iter()
            .any(|call| call.contains("worktree remove"))
    );
}
