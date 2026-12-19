use super::*;

#[test]
fn metadata_lookup_scopes_duplicate_run_names_and_keeps_global_newest() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let first = RunMeta {
        branch: Some("first".into()),
        ..RunMeta::default()
    };
    let second = RunMeta {
        branch: Some("second".into()),
        ..RunMeta::default()
    };
    store.save_meta(repo(), "same-run", &first).unwrap();
    store.save_meta(Uuid::nil(), "same-run", &second).unwrap();
    store
        .connection
        .execute(
            "UPDATE run_meta SET updated_at = CASE WHEN repo_uuid = ?1 THEN 1 ELSE 2 END",
            [repo().hyphenated().to_string()],
        )
        .unwrap();

    assert_eq!(
        store.meta(Some(repo()), "same-run").unwrap().unwrap().meta,
        first
    );
    assert_eq!(
        store
            .meta(Some(Uuid::nil()), "same-run")
            .unwrap()
            .unwrap()
            .meta,
        second
    );
    assert_eq!(store.meta(None, "same-run").unwrap().unwrap().meta, second);
    assert!(store.meta(Some(repo()), "missing").unwrap().is_none());
    assert!(store.meta(None, "missing").unwrap().is_none());
}
