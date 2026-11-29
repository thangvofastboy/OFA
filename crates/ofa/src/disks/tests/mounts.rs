use super::*;

#[test]
fn paths_on_one_volume_yield_it_once() {
    let mounts = [mount("/", "ext4"), mount("/home", "ext4")];
    let found = resolve(["/", "/var", "/home/me", "/tmp"], &mounts);
    let points: Vec<_> = found.iter().map(|m| m.mount_point.as_path()).collect();
    assert_eq!(points, [Path::new("/"), Path::new("/home")]);
}

#[test]
fn the_longest_mount_point_wins() {
    let mounts = [
        mount("/", "ext4"),
        mount("/var", "xfs"),
        mount("/var/lib", "btrfs"),
    ];
    let found = resolve(["/var/lib/docker"], &mounts);
    assert_eq!(found, [mounts[2].clone()]);
}

#[test]
fn a_path_under_no_mount_is_dropped() {
    assert!(resolve(["/x"], &[mount("/home", "ext4")]).is_empty());
}

#[test]
fn tmpfs_counts_as_memory() {
    assert!(mount("/tmp", "tmpfs").is_memory());
    assert!(mount("/run", "ramfs").is_memory());
    assert!(!mount("/", "ext4").is_memory());
}

#[test]
fn btrfs_and_zfs_may_hold_snapshots() {
    assert!(mount("/", "btrfs").may_hold_snapshots());
    assert!(mount("/", "ZFS").may_hold_snapshots());
    assert!(!mount("/", "ext4").may_hold_snapshots());
    assert!(!mount("/tmp", "tmpfs").may_hold_snapshots());
}

#[test]
fn subvolumes_of_one_device_count_once_keeping_the_first_path() {
    let device = |point: &str| Mount {
        name: "/dev/nvme0n1p2".into(),
        ..mount(point, "btrfs")
    };
    let mounts = [device("/"), device("/home")];
    let found = resolve(["/home/me", "/var"], &mounts);
    assert_eq!(found, [mounts[1].clone()]);
}

#[test]
fn mounts_with_no_device_name_stay_apart() {
    let blank = |point: &str| Mount {
        name: String::new(),
        ..mount(point, "tmpfs")
    };
    let mounts = [blank("/tmp"), blank("/run")];
    assert_eq!(resolve(["/tmp", "/run"], &mounts).len(), 2);
}

#[test]
fn tmpfs_mounts_of_equal_size_stay_apart() {
    let same = |point: &str| Mount {
        name: "tmpfs".into(),
        ..mount(point, "tmpfs")
    };
    let mounts = [same("/home/me"), same("/tmp")];
    assert_eq!(resolve(["/home/me", "/tmp"], &mounts).len(), 2);
}

#[cfg(unix)]
#[test]
fn a_symlinked_path_resolves_to_the_volume_it_points_into() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = std::fs::canonicalize(temp.path()).unwrap();
    let real = root.join("real");
    std::fs::create_dir(&real).unwrap();
    let link = root.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let mounts = [mount("/", "ext4"), mount(real.to_str().unwrap(), "xfs")];
    // Without following the link, the path sits on the root mount.
    assert_eq!(resolve([&link], &mounts), [mounts[0].clone()]);
    assert_eq!(resolve_real([&link], &mounts), [mounts[1].clone()]);
}
