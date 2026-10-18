use super::*;
use rusqlite::Connection;

#[test]
fn a_ledger_of_the_previous_schema_gains_the_host_columns() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    {
        let mut connection = Connection::open(&path).unwrap();
        let transaction = connection.transaction().unwrap();
        for step in &crate::ledger::migrate::STEPS[..3] {
            transaction.execute_batch(step).unwrap();
        }
        transaction.pragma_update(None, "user_version", 3).unwrap();
        transaction.commit().unwrap();
        connection
            .execute(
                "INSERT INTO run_meta (repo_uuid, run_id, worktree, updated_at) \
                 VALUES (?1, 'old', '/wt/old', 1)",
                [repo().hyphenated().to_string()],
            )
            .unwrap();
    }
    let store = Store::open(&path).unwrap();
    let old = store.meta(Some(repo()), "old").unwrap().unwrap();
    assert_eq!(old.meta.host, None);
    assert_eq!(old.meta.worktree.as_deref(), Some("/wt/old"));
    assert_eq!(store.worktrees().unwrap()[0].run, "old");
}

#[test]
fn a_remote_runs_host_is_kept_and_its_worktree_is_not_local() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let meta = RunMeta {
        branch: Some("fix".into()),
        host: Some("me@box".into()),
        worktree: Some("/home/me/wt".into()),
        ..RunMeta::default()
    };
    store.save_meta(repo(), "r1", &meta).unwrap();
    // A later save without a worktree, such as a re-record, keeps both.
    let bare = RunMeta {
        branch: Some("fix".into()),
        ..RunMeta::default()
    };
    store.save_meta(repo(), "r1", &bare).unwrap();
    let stored = store.meta(Some(repo()), "r1").unwrap().unwrap();
    assert_eq!(stored.meta.host.as_deref(), Some("me@box"));
    assert_eq!(stored.meta.worktree.as_deref(), Some("/home/me/wt"));
    assert!(store.worktrees().unwrap().is_empty());
    assert_eq!(store.worktrees_on(Some("me@box")).unwrap().len(), 1);
    let since = chrono::Utc::now() - chrono::Duration::days(1);
    assert_eq!(store.remote_hosts(since, 8).unwrap(), ["me@box"]);
}
