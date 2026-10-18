use super::*;
use crate::config_sync::{Change, Entry, apply_pull, local_entries, plan_pull, refuse_secrets};

const COMPANY: &str = "name = \"Shop\"\n";

fn entry(slug: &str, content: &str) -> Entry {
    Entry {
        slug: slug.into(),
        content: content.into(),
    }
}

#[test]
fn local_files_are_read_by_slug_and_bad_names_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert!(local_entries(&dir.path().join("none")).unwrap().is_empty());
    fs::write(dir.path().join("b.toml"), COMPANY).unwrap();
    fs::write(dir.path().join("a.toml"), COMPANY).unwrap();
    fs::write(dir.path().join("notes.txt"), "x").unwrap();
    let found = local_entries(dir.path()).unwrap();
    assert_eq!(
        found.iter().map(|e| e.slug.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    fs::write(dir.path().join("Bad Name.toml"), COMPANY).unwrap();
    assert!(matches!(
        local_entries(dir.path()),
        Err(Error::Rejected { .. })
    ));
}

#[test]
fn a_file_that_looks_like_it_holds_a_secret_is_refused() {
    assert!(refuse_secrets(&[entry("a", COMPANY)]).is_ok());
    for secret in [
        "ghp_abcdef",
        "-----BEGIN PRIVATE KEY",
        "sk-ant-xyz",
        "lin_api_1",
    ] {
        let found = refuse_secrets(&[
            entry("a", COMPANY),
            entry("b", &format!("k = \"{secret}\"")),
        ]);
        assert!(
            matches!(found, Err(Error::LooksSecret { slug }) if slug == "b"),
            "{secret}"
        );
    }
}

#[test]
fn pulling_is_planned_per_file() {
    let local = [entry("same", COMPANY), entry("old", COMPANY)];
    let remote = [
        entry("same", COMPANY),
        entry("old", "name = \"New\"\n"),
        entry("fresh", COMPANY),
    ];
    assert_eq!(
        plan_pull(&local, &remote),
        [
            Change::Same("same".into()),
            Change::Changed("old".into()),
            Change::New("fresh".into())
        ]
    );
}

#[test]
fn a_pull_writes_new_and_changed_files_and_backs_up_what_it_replaces() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("old.toml"), COMPANY).unwrap();
    fs::write(dir.path().join("same.toml"), COMPANY).unwrap();
    let remote = [
        entry("old", "name = \"Renamed\"\n"),
        entry("same", COMPANY),
        entry("fresh", COMPANY),
    ];
    let changes = apply_pull(dir.path(), &remote).unwrap();
    assert_eq!(changes.len(), 3);
    assert_eq!(
        fs::read_to_string(dir.path().join("old.toml")).unwrap(),
        "name = \"Renamed\"\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("old.toml.bak")).unwrap(),
        COMPANY
    );
    assert!(dir.path().join("fresh.toml").exists());
    assert!(!dir.path().join("same.toml.bak").exists());
}

#[test]
fn one_bad_file_stops_the_whole_pull_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [
        entry("../escape", COMPANY),
        entry("default", COMPANY),
        entry("broken", "this is = not [valid"),
        entry("secret", "name = \"x\"\ntoken = \"ghp_123\"\n"),
    ] {
        let remote = [entry("good", COMPANY), bad];
        assert!(apply_pull(dir.path(), &remote).is_err());
        assert!(!dir.path().join("good.toml").exists());
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
