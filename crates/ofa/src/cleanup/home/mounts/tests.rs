#![allow(clippy::unwrap_used)]
use super::*;
use std::os::unix::fs::symlink;

const TABLE: &[u8] = b"\
24 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
30 24 259:3 / /home rw,relatime shared:2 - ext4 /dev/nvme0n1p3 rw
40 24 8:17 / /media/u/USB\\040Stick rw,nosuid shared:3 master:1 - vfat /dev/sdb1 rw
41 24 0:50 / /mnt/nfs rw shared:4 - nfs4 server:/x rw
42 24 7:1 / /snap/core/123 ro shared:5 - squashfs /dev/loop1 ro
43 24 8:17 / /media/u/again rw - vfat /dev/sdb1 rw
44 24 259:2 /srv/data /data rw - ext4 /dev/nvme0n1p2 rw
45 24 0:60 / /run/user/1000 rw - tmpfs tmpfs rw
not a mount line
";

fn paths(points: &[&str]) -> Vec<PathBuf> {
    points.iter().map(PathBuf::from).collect()
}

#[test]
fn the_parser_decodes_escapes_and_reads_the_type_after_the_optional_fields() {
    let found: Vec<(PathBuf, &[u8])> = mounts(TABLE)
        .map(|mount| (mount.point, mount.kind))
        .collect();
    assert_eq!(
        found[2],
        (PathBuf::from("/media/u/USB Stick"), &b"vfat"[..])
    );
    assert_eq!(found[3].1, b"nfs4");
    // No optional fields at all.
    assert_eq!(found[5], (PathBuf::from("/media/u/again"), &b"vfat"[..]));
    assert_eq!(mounts(TABLE).nth(6).unwrap().root, b"/srv/data");
    assert!(found.iter().all(|(point, _)| point.is_absolute()));
}

#[test]
fn unescape_decodes_only_octal_triples() {
    assert_eq!(unescape(br"a\040b\134c"), b"a b\\c");
    assert_eq!(unescape(br"a\04"), br"a\04");
    assert_eq!(unescape(br"a\999"), br"a\999");
}

#[test]
fn network_virtual_and_home_mounts_are_skipped_and_each_file_system_listed_once() {
    assert_eq!(
        others(TABLE, Path::new("/home/u")),
        paths(&["/", "/media/u/USB Stick", "/data"])
    );
}

#[test]
fn home_on_the_root_mount_skips_the_root_mount() {
    assert_eq!(
        others(TABLE, Path::new("/root")),
        paths(&["/home", "/media/u/USB Stick", "/data"])
    );
}

#[test]
fn at_most_max_mounts_are_listed() {
    let table: String = (0..MAX_MOUNTS + 5)
        .map(|n| format!("{n} 1 8:{n} / /m/{n} rw - ext4 /dev/x rw\n"))
        .collect();
    assert_eq!(others(table.as_bytes(), Path::new("/h")).len(), MAX_MOUNTS);
}

#[test]
fn the_trash_is_the_users_own_folder_never_a_link() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let mount = temp.path();
    fs::create_dir(mount.join(".Trash-1000")).unwrap();
    fs::create_dir(mount.join(".Trash-1001")).unwrap();
    fs::create_dir_all(mount.join(".Trash/1000")).unwrap();
    assert_eq!(
        trash_in(mount, 1000),
        [mount.join(".Trash-1000"), mount.join(".Trash/1000")]
    );
    assert_eq!(trash_in(mount, 1002), Vec::<PathBuf>::new());
    fs::create_dir(mount.join("elsewhere")).unwrap();
    symlink(mount.join("elsewhere"), mount.join(".Trash-1003")).unwrap();
    assert!(trash_in(mount, 1003).is_empty());
}

#[test]
fn a_mount_table_past_the_bound_is_refused() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let path = temp.path().join("mountinfo");
    fs::write(&path, TABLE).unwrap();
    assert_eq!(read_mountinfo(&path).unwrap(), TABLE);
    let long = vec![b' '; usize::try_from(MAX_MOUNTINFO).unwrap() + 1];
    fs::write(&path, long).unwrap();
    assert_eq!(
        read_mountinfo(&path).unwrap_err().kind(),
        io::ErrorKind::FileTooLarge
    );
}
