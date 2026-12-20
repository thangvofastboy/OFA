use super::*;
use crate::databases::store::{load, new_id, save, upsert};

#[test]
fn a_saved_list_reads_back_and_holds_no_password() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("databases.toml");
    assert!(load(&path).unwrap().is_empty());
    let sqlite = Connection {
        id: "local".into(),
        name: "Local".into(),
        kind: Kind::Sqlite,
        host: String::new(),
        path: Some("/home/me/app.db".into()),
        ..postgres()
    };
    let list = vec![postgres(), sqlite];
    save(&path, &list).unwrap();
    assert_eq!(load(&path).unwrap(), list);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[[connection]]"));
    assert!(!text.to_lowercase().contains("password"));
}

#[test]
fn invalid_or_repeated_entries_are_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("databases.toml");
    std::fs::write(
        &path,
        "[[connection]]\nid = \"a\"\nname = \"A\"\nkind = \"postgres\"\nhost = \"db\"\n\
         [[connection]]\nid = \"a\"\nname = \"Again\"\nkind = \"postgres\"\nhost = \"db\"\n\
         [[connection]]\nid = \"b\"\nname = \"B\"\nkind = \"postgres\"\nhost = \"-x\"\n",
    )
    .unwrap();
    let ids: Vec<_> = load(&path).unwrap().into_iter().map(|c| c.id).collect();
    assert_eq!(ids, ["a"]);
}

#[test]
fn a_name_is_not_taken_twice_and_ids_stay_unique() {
    let list = vec![postgres()];
    let again = Connection {
        id: "other".into(),
        name: "app".into(),
        ..postgres()
    };
    assert!(matches!(upsert(&list, again), Err(Error::Duplicate(_))));
    let renamed = Connection {
        name: "Renamed".into(),
        ..postgres()
    };
    assert_eq!(upsert(&list, renamed).unwrap()[0].name, "Renamed");
    assert_eq!(new_id(&list, "App"), "app-2");
    assert_eq!(new_id(&list, "Other"), "other");
}

#[test]
fn a_second_long_name_still_gets_a_valid_id() {
    let long = "x".repeat(200);
    let first = Connection {
        id: new_id(&[], &long),
        name: long.clone(),
        ..postgres()
    };
    let second = new_id(std::slice::from_ref(&first), &long);
    assert_ne!(second, first.id);
    assert!(valid_id(&second), "{second}");
}

#[test]
fn a_change_keeps_entries_the_app_cannot_use_yet() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("databases.toml");
    std::fs::write(
        &path,
        "[[connection]]\nid = \"later\"\nname = \"Later\"\nkind = \"sqlite\"\npath = \"~/app.db\"\n",
    )
    .unwrap();
    assert!(load(&path).unwrap().is_empty());
    let raw = crate::databases::store::load_raw(&path).unwrap();
    let next = upsert(&raw, postgres()).unwrap();
    save(&path, &next).unwrap();
    let ids: Vec<_> = crate::databases::store::load_raw(&path)
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, ["later", "app"]);
}

#[cfg(unix)]
#[test]
fn a_save_writes_through_a_symlinked_list() {
    let dir = tempfile::tempdir().unwrap();
    let dotfiles = dir.path().join("dotfiles");
    std::fs::create_dir(&dotfiles).unwrap();
    let real = dotfiles.join("databases.toml");
    std::fs::write(&real, "").unwrap();
    let link = dir.path().join("databases.toml");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    save(&link, &[]).unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert!(load(&real).unwrap().is_empty());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}
