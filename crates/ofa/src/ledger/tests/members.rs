use super::*;

fn meta(company: &str, member: Option<&str>, branch: &str) -> RunMeta {
    RunMeta {
        branch: Some(branch.into()),
        company: Some(company.into()),
        member_id: member.map(str::to_owned),
        ..RunMeta::default()
    }
}

#[test]
fn a_companys_open_runs_are_its_members_recent_ones() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    // No ledger yet: nothing is open.
    let since = chrono::Utc::now() - chrono::Duration::days(7);
    assert!(
        read_company_open_runs(&path, "shop", since)
            .unwrap()
            .is_empty()
    );
    let mut store = Store::open(&path).unwrap();
    store
        .save_meta(repo(), "r1", &meta("shop", Some("ada"), "a"))
        .unwrap();
    store
        .save_meta(repo(), "r2", &meta("shop", Some("bob"), "b"))
        .unwrap();
    store
        .save_meta(repo(), "r3", &meta("shop", None, "c"))
        .unwrap();
    store
        .save_meta(repo(), "r4", &meta("other", Some("ada"), "d"))
        .unwrap();
    drop(store);
    let runs = read_company_open_runs(&path, "shop", since).unwrap();
    let mut members: Vec<_> = runs
        .iter()
        .filter_map(|run| run.stored.meta.member_id.as_deref())
        .collect();
    members.sort_unstable();
    assert_eq!(members, ["ada", "bob"]);
    // Runs older than `since` are not open work.
    let later = chrono::Utc::now() + chrono::Duration::days(1);
    assert!(
        read_company_open_runs(&path, "shop", later)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn open_runs_start_at_their_first_entry_and_merges_count_by_member() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let week = chrono::Utc::now() - chrono::Duration::days(7);
    assert!(
        read_company_merged_counts(&path, "shop", week)
            .unwrap()
            .is_empty()
    );
    let mut store = Store::open(&path).unwrap();
    for (name, member) in [("r1", "ada"), ("r2", "ada"), ("r3", "bob"), ("r4", "ada")] {
        store
            .append(
                &run(name),
                &entry(TimelineKind::Dispatched),
                Some(&meta("shop", Some(member), name)),
            )
            .unwrap();
    }
    for name in ["r1", "r2", "r3"] {
        for verdict in ["review", "approve"] {
            let mut verdict_entry = entry(TimelineKind::ReviewVerdict);
            verdict_entry.payload = serde_json::json!({ "verdict": verdict });
            store.append(&run(name), &verdict_entry, None).unwrap();
        }
        store
            .append(&run(name), &entry(TimelineKind::Merged), None)
            .unwrap();
    }
    drop(store);
    assert_eq!(
        read_company_merged_counts(&path, "shop", week).unwrap(),
        [("ada".to_owned(), 2), ("bob".to_owned(), 1)]
    );
    let merged: Vec<_> = read_company_merged_runs(&path, "shop", week)
        .unwrap()
        .into_iter()
        .map(|run| run.run)
        .collect();
    let mut sorted = merged.clone();
    sorted.sort();
    assert_eq!(sorted, ["r1", "r2", "r3"]);
    // Merges before `since` are not this week's.
    let later = chrono::Utc::now() + chrono::Duration::days(1);
    assert!(
        read_company_merged_counts(&path, "shop", later)
            .unwrap()
            .is_empty()
    );
    assert!(
        read_company_merged_runs(&path, "shop", later)
            .unwrap()
            .is_empty()
    );
    // The one run still open started at its dispatch.
    let open = read_company_open_runs(&path, "shop", week).unwrap();
    let [open] = open.as_slice() else {
        panic!("expected one open run: {open:?}");
    };
    assert_eq!(open.stored.meta.branch.as_deref(), Some("r4"));
    assert_eq!(open.run, "r4");
    let started = open.started.unwrap();
    assert!((chrono::Utc::now() - started).num_seconds() < 60);
}
