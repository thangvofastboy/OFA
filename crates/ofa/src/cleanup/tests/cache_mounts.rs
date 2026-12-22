//! Removing a project artifact that holds a mount point: refused, so
//! `remove_dir_all` never deletes another disk's files through it.
#![cfg(target_os = "linux")]

use super::*;
use crate::cleanup::{
    CacheSize,
    caches::Cache,
    remove::{Changed, Reason, refuse_mounts, remove_cache_with},
};

/// A mount table holding one mount at `point`.
fn table(point: &Path) -> Vec<u8> {
    format!("36 35 98:0 / {} rw - ext4 /dev/sdb1 rw\n", point.display()).into_bytes()
}

#[test]
fn an_artifact_holding_a_mount_is_refused_and_keeps_its_files() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let web = temp.path().canonicalize().unwrap().join("web");
    touch(&web, "package.json");
    touch(&web, "node_modules/disk/data");
    let cache = Cache {
        busy: false,
        kind: Kind::Node,
        outside_repo: true,
        path: web.join("node_modules"),
        root: web.clone(),
        size: CacheSize::Exact(1),
        walked: true,
    };
    let mounted = table(&web.join("node_modules/disk"));
    let refused = remove_cache_with(&cache, |path| refuse_mounts(path, Ok(mounted)));
    assert!(
        matches!(refused, Err(Reason::Changed(Changed::Mounted))),
        "{refused:?}"
    );
    assert!(web.join("node_modules/disk/data").exists());
    // A mount table that does not read refuses too.
    let unread = remove_cache_with(&cache, |path| {
        refuse_mounts(path, Err(std::io::ErrorKind::FileTooLarge.into()))
    });
    assert!(matches!(unread, Err(Reason::Failed(_))), "{unread:?}");
    // A mount elsewhere does not stop it.
    let elsewhere = table(&web.join("other"));
    let removed = remove_cache_with(&cache, |path| refuse_mounts(path, Ok(elsewhere)));
    assert!(removed.is_ok(), "{removed:?}");
    assert!(!web.join("node_modules").exists());
}
