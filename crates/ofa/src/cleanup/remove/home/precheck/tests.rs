#![allow(clippy::unwrap_used)]
use super::*;
use crate::cleanup::{
    CacheSize, ItemKind,
    home::FileId,
    remove::{Error as RemoveError, home::Error as HomeError},
};
use std::{fs, os::unix::fs::symlink, path::PathBuf};

mod running;

const ID: FileId = FileId { dev: 1, ino: 2 };

fn entry(root: &Path, path: PathBuf, scope: Scope) -> Entry {
    Entry {
        id: ID,
        kind: ItemKind::DevCache,
        name: String::new(),
        path,
        root: root.to_path_buf(),
        root_id: ID,
        scope,
        size: CacheSize::Exact(1),
        ticked: false,
    }
}

#[test]
fn a_revision_installed_again_gives_snap_active() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let machine = temp.path().join("root");
    let home = temp.path().join("home");
    fs::create_dir_all(machine.join("snap/code/290")).unwrap();
    fs::create_dir_all(home.join("snap/code/285")).unwrap();
    fs::create_dir_all(home.join("snap/code/290")).unwrap();
    symlink("290", home.join("snap/code/current")).unwrap();
    let old = entry(&home, home.join("snap/code/285"), Scope::OldRevision);
    assert!(check_in(&old, &machine).is_ok());
    let current = entry(&home, home.join("snap/code/290"), Scope::OldRevision);
    assert!(matches!(
        check_in(&current, &machine),
        Err(Reason::Changed(Changed::SnapActive))
    ));
    fs::create_dir_all(machine.join("snap/code/285")).unwrap();
    assert!(matches!(
        check_in(&old, &machine),
        Err(Reason::Changed(Changed::SnapActive))
    ));
}

#[test]
fn a_toolchain_now_the_default_or_an_override_gives_in_use() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let rustup = temp.path();
    let toolchain = rustup.join("toolchains/1.99.0-x86_64-unknown-linux-gnu");
    fs::create_dir_all(&toolchain).unwrap();
    let settings = rustup.join("settings.toml");
    let old = entry(rustup, toolchain.clone(), Scope::Toolchain);
    // A machine with no `/proc`: no Rust tool runs there.
    let no_proc = rustup.join("machine");
    fs::write(&settings, "default_toolchain = \"stable\"\n").unwrap();
    assert!(check_in(&old, &no_proc).is_ok());
    for now in [
        "default_toolchain = \"1.99.0-x86_64-unknown-linux-gnu\"\n",
        "default_toolchain = \"stable\"\n[overrides]\n\"/w\" = \"1.99.0\"\n",
    ] {
        fs::write(&settings, now).unwrap();
        assert!(
            matches!(
                check_in(&old, &no_proc),
                Err(Reason::Changed(Changed::InUse))
            ),
            "{now}"
        );
    }
}

#[test]
fn unreadable_settings_refuse_the_toolchain() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let rustup = temp.path();
    let toolchain = rustup.join("toolchains/nightly");
    fs::create_dir_all(&toolchain).unwrap();
    let old = entry(rustup, toolchain, Scope::Toolchain);
    let no_proc = rustup.join("machine");
    let result = check_in(&old, &no_proc);
    let Err(Reason::Failed(RemoveError::Home(HomeError::Settings { path, .. }))) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(*path, rustup.join("settings.toml"));
}

#[test]
fn other_scopes_check_nothing_here() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    for scope in [Scope::OldFiles, Scope::Temp, Scope::Trash, Scope::Whole] {
        let gone = entry(temp.path(), temp.path().join("gone"), scope);
        assert!(check(&gone).is_ok(), "{scope:?}");
    }
}
