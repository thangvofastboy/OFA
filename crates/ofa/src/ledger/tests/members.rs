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
        .filter_map(|run| run.meta.member_id.as_deref())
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
