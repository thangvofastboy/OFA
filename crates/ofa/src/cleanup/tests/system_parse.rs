use super::*;
use crate::cleanup::system::{
    JOURNAL_KEEP, MAX_OFFERED, capped, deb_size, is_kernel, journal_reclaimable, of_release,
    offered_packages, parse_autoremove, parse_disabled_snaps, parse_journal_usage, parse_manual,
    parse_release, valid_package, valid_revision, valid_snap,
};
use std::collections::HashSet;

const SIMULATION: &str = "\
NOTE: This is only a simulation!
      apt-get needs root privileges for real execution.
Reading package lists...
The following packages will be REMOVED:
  libfoo1 linux-image-6.8.0-40-generic
Remv libfoo1:i386 [1.0-1]
Remv linux-headers-6.8.0-40 [6.8.0-40.40]
Remv linux-image-6.8.0-40-generic [6.8.0-40.40]
Remv linux-modules-6.8.0-45-generic [6.8.0-45.45]
Remv g++-12 [12.3.0-1]
Remv libfoo1:i386 [1.0-1]
Remv Bad_Name [1]
Remv --purge [1]
Remv
Inst something [1]
0 upgraded, 0 newly installed, 5 to remove and 0 not upgraded.
";

#[test]
fn autoremove_keeps_valid_names_once_in_order() {
    assert_eq!(
        parse_autoremove(SIMULATION),
        [
            "libfoo1:i386",
            "linux-headers-6.8.0-40",
            "linux-image-6.8.0-40-generic",
            "linux-modules-6.8.0-45-generic",
            "g++-12",
        ]
    );
}

#[test]
fn package_names_follow_debian_policy_with_multiarch() {
    for valid in [
        "a",
        "0ad",
        "g++-12",
        "libc6:amd64",
        "lib.x-1+2:arm-64",
        "x:i386",
    ] {
        assert!(valid_package(valid), "{valid}");
    }
    let long = "a".repeat(129);
    let long_arch = format!("a:{}", "b".repeat(33));
    for invalid in [
        "",
        "-a",
        "+a",
        ".a",
        "A",
        "a_b",
        "a b",
        "a;rm",
        "a:",
        "a:B",
        "a:b:c",
        ":a",
        "a/b",
        "ä",
        long.as_str(),
        long_arch.as_str(),
    ] {
        assert!(!valid_package(invalid), "{invalid}");
    }
    assert!(valid_package(&"a".repeat(128)));
}

#[test]
fn snap_names_allow_an_instance_key_and_revisions_are_digits_or_local() {
    for valid in ["core20", "gnome-42-2204", "lxd_test", "a1_b2", "x"] {
        assert!(valid_snap(valid), "{valid}");
    }
    for invalid in [
        "",
        "-core",
        "core-",
        "Core",
        "core_",
        "_key",
        "core_Key",
        "core_a_b",
        "core_12345678901",
        "123",
        "core.20",
        "--revision=1",
        &"a".repeat(41),
    ] {
        assert!(!valid_snap(invalid), "{invalid}");
    }
    for valid in ["1", "2015", "x1", "x42"] {
        assert!(valid_revision(valid), "{valid}");
    }
    for invalid in ["", "x", "-1", "1x", "x-1", "1.0", "y1", &"9".repeat(21)] {
        assert!(!valid_revision(invalid), "{invalid}");
    }
}

#[test]
fn only_disabled_valid_snap_rows_are_kept() {
    let listed = "\
Name      Version   Rev    Tracking       Publisher    Notes
core20    20230801  2015   latest/stable  canonical**  base
core20    20230622  1974   latest/stable  canonical**  base,disabled
lxd_test  5.0       x3     -              -            disabled
firefox   120.0     3358   latest/stable  mozilla**    disabled
firefox   120.0     3358   latest/stable  mozilla**    disabled
Bad       1.0       12     latest/stable  me           disabled
gone      1.0       -1     latest/stable  me           disabled
short     disabled
noted     1.0       7      latest/stable  me           notdisabled
";
    assert_eq!(
        parse_disabled_snaps(listed),
        [
            ("core20".to_owned(), "1974".to_owned()),
            ("lxd_test".to_owned(), "x3".to_owned()),
            ("firefox".to_owned(), "3358".to_owned()),
        ]
    );
}

#[test]
fn journal_usage_is_read_in_binary_units() {
    let line =
        |size: &str| format!("Archived and active journals take up {size} in the file system.\n");
    assert_eq!(parse_journal_usage(&line("512B")), Some(512));
    assert_eq!(parse_journal_usage(&line("8.0K")), Some(8 * 1024));
    assert_eq!(
        parse_journal_usage(&line("498.2M")),
        Some((498.2f64 * 1024. * 1024.).round() as u64)
    );
    assert_eq!(
        parse_journal_usage(&line("1.5G")),
        Some(3 * 512 * 1024 * 1024)
    );
    for garbage in [
        "",
        "take up",
        "take up M",
        "take up 12",
        "take up 1.2Q",
        "take up -1M",
        "take up 1e9G",
    ] {
        assert_eq!(parse_journal_usage(garbage), None, "{garbage}");
    }
    assert_eq!(parse_journal_usage(&line("99999999999E")), None);
}

#[test]
fn the_journal_frees_what_is_over_the_size_kept() {
    assert_eq!(journal_reclaimable(0), 0);
    assert_eq!(journal_reclaimable(JOURNAL_KEEP), 0);
    assert_eq!(journal_reclaimable(JOURNAL_KEEP - 1), 0);
    assert_eq!(journal_reclaimable(JOURNAL_KEEP + 7), 7);
    assert_eq!(JOURNAL_KEEP, 200 * 1024 * 1024);
}

#[test]
fn the_running_kernel_is_matched_on_whole_parts() {
    let release = "6.8.0-45-generic";
    for running in [
        "linux-image-6.8.0-45-generic",
        "linux-modules-extra-6.8.0-45-generic",
        "linux-headers-6.8.0-45",
        "linux-hwe-6.8-headers-6.8.0-45",
        "linux-image-6.8.0-45-generic:amd64",
    ] {
        assert!(of_release(running, release), "{running}");
    }
    for other in [
        "linux-image-6.8.0-450-generic",
        "linux-image-6.8.0-4-generic",
        "linux-image-16.8.0-45-generic",
        "linux-headers-6.8.0-40",
        "libfoo1",
    ] {
        assert!(!of_release(other, release), "{other}");
    }
    // A release without a flavour is matched whole.
    assert!(of_release("linux-image-6.1.0-13", "6.1.0-13"));
    assert!(!of_release("linux-image-6.1.0-130", "6.1.0-13"));
}

#[test]
fn every_flavour_of_the_running_kernel_is_matched() {
    for (release, running) in [
        (
            "6.8.0-1012-nvidia-64k",
            "linux-headers-6.8.0-1012-nvidia-64k",
        ),
        (
            "6.8.0-1012-nvidia-64k",
            "linux-nvidia-64k-headers-6.8.0-1012",
        ),
        ("6.8.0-1012-nvidia-64k", "linux-image-6.8.0-1012-nvidia-64k"),
        ("6.8.0-45-generic-64k", "linux-headers-6.8.0-45-generic-64k"),
        ("6.8.0-45-generic-64k", "linux-modules-6.8.0-45-generic-64k"),
        ("6.1.0-13-rt-amd64", "linux-headers-6.1.0-13-rt-amd64"),
        ("6.1.0-13-rt-amd64", "linux-headers-6.1.0-13-common-rt"),
        ("6.1.0-13-rt-amd64", "linux-image-6.1.0-13-rt-amd64"),
    ] {
        assert!(of_release(running, release), "{running} of {release}");
    }
    for (release, other) in [
        (
            "6.8.0-1012-nvidia-64k",
            "linux-headers-6.8.0-10120-nvidia-64k",
        ),
        (
            "6.8.0-1012-nvidia-64k",
            "linux-headers-6.8.0-1011-nvidia-64k",
        ),
        ("6.1.0-13-rt-amd64", "linux-headers-6.1.0-12-rt-amd64"),
    ] {
        assert!(!of_release(other, release), "{other} of {release}");
    }
}

#[test]
fn kernel_packages_are_versioned_linux_packages() {
    for kernel in [
        "linux-image-6.8.0-40-generic",
        "linux-headers-6.8.0-40",
        "linux-hwe-6.8-headers-6.8.0-40",
        "linux-modules-6.8.0-40-generic:amd64",
    ] {
        assert!(is_kernel(kernel), "{kernel}");
    }
    for other in [
        "linux-firmware",
        "linux-libc-dev",
        "linux-image-generic",
        "libfoo1",
        "g++-12",
    ] {
        assert!(!is_kernel(other), "{other}");
    }
}

#[test]
fn offered_packages_skip_manual_ones_and_the_running_kernel() {
    let names = parse_autoremove(SIMULATION);
    let manual: HashSet<String> = parse_manual("g++-12\nBad Name\n\n");
    let (packages, more) = offered_packages(names.clone(), &manual, Some("6.8.0-45-generic"));
    let offered: Vec<(&str, bool)> = packages
        .iter()
        .map(|package| (package.name.as_str(), package.kernel))
        .collect();
    assert_eq!(
        offered,
        [
            ("libfoo1:i386", false),
            ("linux-headers-6.8.0-40", true),
            ("linux-image-6.8.0-40-generic", true),
        ]
    );
    assert_eq!(more, 0);

    // An unknown running kernel offers no kernel package at all.
    let (packages, _) = offered_packages(names, &manual, None);
    assert!(
        packages.iter().all(|package| !package.kernel),
        "{packages:?}"
    );
    assert_eq!(packages.len(), 1);
}

#[test]
fn a_release_must_look_like_one() {
    assert_eq!(
        parse_release("6.8.0-45-generic\n").as_deref(),
        Some("6.8.0-45-generic")
    );
    for garbage in ["", "\n", "generic", "6.8 0", "6.8;rm", &"6".repeat(65)] {
        assert_eq!(parse_release(garbage), None, "{garbage}");
    }
}

#[test]
fn oversized_input_offers_at_most_the_cap_and_counts_the_rest() {
    let mut simulation = String::new();
    for index in 0..MAX_OFFERED + 40 {
        simulation.push_str(&format!("Remv lib{index} [1]\n"));
    }
    // A line too long to be a name is dropped, not cut.
    simulation.push_str(&format!("Remv {} [1]\n", "a".repeat(10_000)));
    let names = parse_autoremove(&simulation);
    assert_eq!(names.len(), MAX_OFFERED + 40);
    let (packages, more) = offered_packages(names, &HashSet::new(), Some("6.8.0-45-generic"));
    assert_eq!(packages.len(), MAX_OFFERED);
    assert_eq!(more, 40);

    let mut listed = String::from("Name Version Rev Tracking Publisher Notes\n");
    for index in 0..MAX_OFFERED + 3 {
        listed.push_str(&format!(
            "snap{index} 1.0 {index} latest/stable me disabled\n"
        ));
    }
    let (pairs, more) = capped(parse_disabled_snaps(&listed));
    assert_eq!(pairs.len(), MAX_OFFERED);
    assert_eq!(more, 3);

    let garbage: String = (0..100_000u32)
        .map(|index| char::from_u32(index % 0xD7FF).unwrap_or('?'))
        .collect();
    assert!(parse_autoremove(&garbage).is_empty());
    assert!(parse_disabled_snaps(&garbage).is_empty());
    assert_eq!(parse_journal_usage(&garbage), None);
}

#[test]
fn the_apt_cache_counts_only_deb_files_directly_inside() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let archives = temp.path().join("archives");
    fs::create_dir_all(archives.join("partial")).unwrap();
    fs::write(archives.join("a_1_amd64.deb"), [0; 10]).unwrap();
    fs::write(archives.join("b_1_all.deb"), [0; 5]).unwrap();
    fs::write(archives.join("lock"), [0; 100]).unwrap();
    fs::write(archives.join("partial/c.deb"), [0; 100]).unwrap();
    fs::create_dir(archives.join("dir.deb")).unwrap();
    assert_eq!(deb_size(&archives).unwrap(), CacheSize::Exact(15));
    assert!(matches!(
        deb_size(&temp.path().join("missing")),
        Err(system::Error::Read { .. })
    ));
}

#[test]
fn the_journal_is_measured_from_the_blocks_of_its_files() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dirs = [
        temp.path().join("var/log/journal"),
        temp.path().join("run/log/journal"),
    ];
    // No journal directory at all: journalctl has to be asked.
    assert_eq!(system::journal_blocks(&dirs), None);
    let machine = dirs[0].join("0123");
    fs::create_dir_all(&machine).unwrap();
    assert_eq!(system::journal_blocks(&dirs), Some(0));
    fs::write(machine.join("system.journal"), [1; 10_000]).unwrap();
    fs::write(machine.join("user-1000.journal~"), [1; 10_000]).unwrap();
    fs::write(machine.join("notes.txt"), [1; 100_000]).unwrap();
    let measured = system::journal_blocks(&dirs).unwrap();
    // Whole blocks of both journal files, and nothing of the other file.
    assert!((20_000..100_000).contains(&measured), "{measured}");
}

#[cfg(unix)]
#[test]
fn a_journal_file_the_user_cannot_read_is_still_counted() {
    use std::os::unix::fs::PermissionsExt;
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dirs = [temp.path().join("var/log/journal")];
    let machine = dirs[0].join("0123");
    fs::create_dir_all(&machine).unwrap();
    let journal = machine.join("system.journal");
    fs::write(&journal, [1; 10_000]).unwrap();
    let readable = system::journal_blocks(&dirs).unwrap();
    fs::set_permissions(&journal, fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(system::journal_blocks(&dirs), Some(readable));
    assert!(readable >= 10_000);
}

#[test]
fn a_journal_over_the_size_kept_offers_up_to_the_rest() {
    let over = system::journal_entry(JOURNAL_KEEP + 300 * 1024 * 1024).unwrap();
    assert_eq!(over.kind(), ItemKind::Journal);
    assert_eq!(
        over.size(),
        Some(Size {
            bytes: 300 * 1024 * 1024,
            exact: false
        })
    );
    assert_eq!(system::journal_entry(JOURNAL_KEEP), None);
    assert_eq!(system::journal_entry(0), None);
}
