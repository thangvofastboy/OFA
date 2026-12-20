use super::*;
use crate::cleanup::{
    remove::{
        Changed, PackageState, Reason, Stayed, SystemRemoveError, apt_clean_args, dpkg_remove_args,
        dpkg_status_args, ended, journal_vacuum_args, parse_status, pkexec_args, refused, removed,
        snap_remove_args, tail,
    },
    system::{
        self, APT_GET, DPKG, JOURNAL_KEEP, JOURNALCTL, Package, SNAP, Snap, valid_package,
        valid_revision, valid_snap,
    },
};
use std::collections::HashSet;

/// Text no builder may ever pass on.
const GARBAGE: &[&str] = &[
    "",
    "-rf",
    "--purge",
    "--force-all",
    "foo bar",
    "a;b",
    "$(id)",
    "`id`",
    "../x",
    "/etc/passwd",
    "LIBFOO",
    "x\n",
    "x\0y",
    "*",
    "foo:",
    "foo:AMD64",
    "-",
];

fn snap(name: &str, revision: &str) -> Snap {
    Snap {
        name: name.into(),
        revision: revision.into(),
        size: None,
    }
}

#[test]
fn every_removal_runs_one_of_four_fixed_programs_by_absolute_path() {
    let snap_args = snap_remove_args(&snap("core20", "1974")).unwrap();
    let dpkg = dpkg_remove_args(["libold1"]).unwrap();
    let firsts = [
        apt_clean_args()[0],
        dpkg[0].as_str(),
        snap_args[0].as_str(),
        journal_vacuum_args()[0],
    ];
    assert_eq!(firsts, [APT_GET, DPKG, SNAP, JOURNALCTL]);
    assert!(
        firsts
            .iter()
            .all(|program| Path::new(program).is_absolute())
    );
}

#[test]
fn the_fixed_commands_are_exactly_these() {
    assert_eq!(apt_clean_args(), ["/usr/bin/apt-get", "clean"]);
    assert_eq!(
        journal_vacuum_args(),
        ["/usr/bin/journalctl", "--vacuum-size=200M"]
    );
    // journalctl's M is 1024 squared, the size the scan counts as kept.
    assert_eq!(JOURNAL_KEEP, 200 * 1024 * 1024);
}

#[test]
fn dpkg_removes_the_named_packages_after_a_double_dash_and_never_purges() {
    assert_eq!(
        dpkg_remove_args(["libold1", "linux-image-6.8.0-40-generic", "lib32z1:i386"]).unwrap(),
        [
            "/usr/bin/dpkg",
            "--remove",
            "--",
            "libold1",
            "linux-image-6.8.0-40-generic",
            "lib32z1:i386"
        ]
    );
    assert_eq!(
        dpkg_status_args(["libold1"]).unwrap(),
        ["-s", "--", "libold1"]
    );
    assert_eq!(dpkg_remove_args([]), None);
    assert_eq!(dpkg_status_args([]), None);
}

#[test]
fn a_builder_refuses_any_name_that_is_not_valid() {
    for garbage in GARBAGE {
        assert!(!valid_package(garbage), "{garbage:?}");
        assert_eq!(dpkg_remove_args([*garbage]), None, "{garbage:?}");
        assert_eq!(dpkg_remove_args(["libold1", garbage]), None, "{garbage:?}");
        assert_eq!(dpkg_status_args(["libold1", garbage]), None, "{garbage:?}");
        assert_eq!(
            snap_remove_args(&snap(garbage, "1974")),
            None,
            "{garbage:?}"
        );
        assert_eq!(
            snap_remove_args(&snap("core20", garbage)),
            None,
            "{garbage:?}"
        );
    }
    assert_eq!(snap_remove_args(&snap("core20", "1974;rm")), None);
}

#[test]
fn a_snap_revision_is_removed_from_the_structs_own_fields() {
    assert_eq!(
        snap_remove_args(&snap("firefox_beta", "x12")).unwrap(),
        [
            "/usr/bin/snap",
            "remove",
            "--revision=x12",
            "--",
            "firefox_beta"
        ]
    );
}

#[test]
fn builders_pass_on_nothing_but_fixed_words_and_validated_names() {
    let fixed = [
        APT_GET,
        DPKG,
        SNAP,
        JOURNALCTL,
        "clean",
        "--remove",
        "-s",
        "--",
        "remove",
        "--vacuum-size=200M",
    ];
    let names = ["libold1", "linux-headers-6.8.0-40", "lib32z1:i386"];
    let mut built: Vec<String> = Vec::new();
    built.extend(apt_clean_args().map(str::to_owned));
    built.extend(journal_vacuum_args().map(str::to_owned));
    built.extend(dpkg_remove_args(names).unwrap());
    built.extend(dpkg_status_args(names).unwrap());
    built.extend(snap_remove_args(&snap("core20", "1974")).unwrap());
    for arg in &built {
        let revision = arg.strip_prefix("--revision=").is_some_and(valid_revision);
        assert!(
            fixed.contains(&arg.as_str()) || valid_package(arg) || valid_snap(arg) || revision,
            "{arg:?}"
        );
    }
    // Every name comes after `--`.
    for args in [
        dpkg_remove_args(names).unwrap(),
        snap_remove_args(&snap("core20", "1974")).unwrap().to_vec(),
    ] {
        let dash = args.iter().position(|arg| arg == "--").unwrap();
        assert!(
            args[..dash]
                .iter()
                .all(|arg| !names.contains(&arg.as_str()))
        );
        assert!(
            args[dash + 1..]
                .iter()
                .all(|arg| names.contains(&arg.as_str()) || arg == "core20")
        );
    }
}

#[test]
fn pkexecs_exit_codes_say_whether_the_password_was_given() {
    assert!(ended("dpkg", Some(0), b"").is_ok());
    for code in [126, 127] {
        assert!(matches!(
            ended("dpkg", Some(code), b"anything"),
            Err(Stayed::NotAuthorized)
        ));
    }
    for stderr in [
        &b"dpkg: error: dpkg frontend lock was locked by another process with pid 7"[..],
        b"dpkg: error: dpkg status database is locked by another process",
        b"E: Could not get lock /var/cache/apt/archives/lock. It is held by process 9",
    ] {
        assert!(matches!(ended("dpkg", Some(2), stderr), Err(Stayed::Busy)));
    }
    assert!(matches!(
        ended("dpkg", Some(1), b"dpkg: dependency problems prevent removal of libold1"),
        Err(Stayed::Failed(SystemRemoveError::Failed { program: "dpkg", details })) if details.contains("dependency problems")
    ));
    // Killed by a signal: no code at all.
    assert!(matches!(
        ended("snap", None, b""),
        Err(Stayed::Failed(SystemRemoveError::Failed {
            program: "snap",
            ..
        }))
    ));
}

#[test]
fn a_failures_complaint_keeps_its_end_without_controls() {
    let mut stderr = "noise ".repeat(300).into_bytes();
    stderr.extend_from_slice(b"\x1b[31m\ndpkg: error processing package libold1 (--remove)\n");
    let kept = tail(&stderr);
    assert!(kept.chars().count() <= 400);
    assert!(kept.ends_with("dpkg: error processing package libold1 (--remove)"));
    assert!(!kept.chars().any(char::is_control));
    assert_eq!(tail(b""), "");
}

const STATUS: &str = "Package: gone-but-config\nStatus: deinstall ok config-files\nInstalled-Size: 10\n\nPackage: still\nStatus: install ok installed\nInstalled-Size: 2048\nDescription: a thing\n with: a colon in a continuation line\n\nPackage: half\nStatus: deinstall reinstreq half-installed\n\nPackage: lib32z1\nArchitecture: i386\nStatus: install ok installed\nInstalled-Size: 4\n\nPackage: lib32z1\nArchitecture: amd64\nStatus: deinstall ok config-files\n\nPackage: nostatus\n\nPackage: BAD NAME\nStatus: install ok installed\n";

#[test]
fn the_status_line_says_whether_a_package_is_gone() {
    let status = parse_status(STATUS);
    let state = |name: &str| {
        status
            .iter()
            .find(|stanza| stanza.package == name)
            .map(|stanza| stanza.state)
    };
    assert_eq!(state("gone-but-config"), Some(PackageState::Removed));
    assert_eq!(state("still"), Some(PackageState::Installed));
    assert_eq!(state("half"), Some(PackageState::Half));
    assert_eq!(state("nostatus"), Some(PackageState::Half));
    assert!(status.iter().all(|stanza| stanza.package != "BAD NAME"));
    assert_eq!(
        status
            .iter()
            .find(|stanza| stanza.package == "still")
            .and_then(|stanza| stanza.size),
        Some(2048 * 1024)
    );

    assert!(removed(&status, "gone-but-config"));
    // dpkg knows nothing of it: purged.
    assert!(removed(&status, "never-heard-of"));
    assert!(!removed(&status, "still"));
    assert!(!removed(&status, "half"));
    assert!(!removed(&status, "nostatus"));
    // A qualifier means that architecture only; without one, every copy.
    assert!(removed(&status, "lib32z1:amd64"));
    assert!(!removed(&status, "lib32z1:i386"));
    assert!(!removed(&status, "lib32z1"));
}

#[test]
fn garbage_status_output_is_never_read_as_a_package() {
    for garbage in [
        "",
        "\n\n\n",
        "Status: install ok installed",
        ":::\n\n:",
        "Package:\n",
    ] {
        assert!(parse_status(garbage).is_empty(), "{garbage:?}");
    }
    let huge = "Package: x\nStatus: deinstall ok config-files\n\n".repeat(10_000);
    assert_eq!(parse_status(&huge).len(), 10_000);
}

fn set(names: &[&str]) -> HashSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn only_what_is_still_autoremovable_and_not_manual_goes() {
    let autoremovable = set(&[
        "libold1",
        "handmade",
        "linux-image-6.8.0-40-generic",
        "linux-image-6.8.0-45-generic",
    ]);
    let manual = set(&["handmade"]);
    let release = Some("6.8.0-45-generic");
    let verdict = |name| refused(name, &autoremovable, &manual, release);
    assert!(verdict("libold1").is_none());
    assert!(verdict("linux-image-6.8.0-40-generic").is_none());
    assert!(matches!(
        verdict("handmade"),
        Some(Stayed::Changed(Changed::Manual))
    ));
    assert!(matches!(
        verdict("libnew2"),
        Some(Stayed::Changed(Changed::NotAutoremovable))
    ));
    assert!(matches!(
        verdict("linux-image-6.8.0-45-generic"),
        Some(Stayed::Changed(Changed::RunningKernel))
    ));
    assert!(matches!(
        verdict("-rf"),
        Some(Stayed::Failed(SystemRemoveError::Invalid))
    ));
    // An unknown running kernel lets no kernel go.
    assert!(matches!(
        refused(
            "linux-image-6.8.0-40-generic",
            &autoremovable,
            &manual,
            None
        ),
        Some(Stayed::Changed(Changed::RunningKernel))
    ));
    assert!(refused("libold1", &autoremovable, &manual, None).is_none());
}

#[test]
fn one_prompt_for_all_system_items_and_packages_still_prompt_with_polkit() {
    use crate::cleanup::remove::prompts_for;
    let mut report = Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    };
    assert_eq!(prompts_for(&report.items(), false), 0);
    assert_eq!(prompts_for(&report.items(), true), 0);
    report.system.found = vec![
        system::Entry::AptCache(CacheSize::Exact(1)),
        system::Entry::Package(Package {
            kernel: false,
            name: "libold1".into(),
        }),
        system::Entry::Package(Package {
            kernel: false,
            name: "libold2".into(),
        }),
        system::Entry::Snap(snap("core20", "1974")),
        system::Entry::Snap(snap("core22", "100")),
        system::Entry::Journal(1),
    ];
    assert_eq!(prompts_for(&report.items(), false), 1);
    // The remembered Polkit rule does not cover package or snap removal.
    assert_eq!(prompts_for(&report.items(), true), 1);
}

#[test]
fn pkexec_never_falls_back_to_asking_on_a_terminal() {
    let args = apt_clean_args();
    assert_eq!(
        pkexec_args(&args),
        ["--disable-internal-agent", "/usr/bin/apt-get", "clean"]
    );
    let dpkg = dpkg_remove_args(["libold1"]).unwrap();
    assert_eq!(pkexec_args(&dpkg)[..2], ["--disable-internal-agent", DPKG]);
}

#[test]
fn each_refusal_becomes_its_own_reason() {
    assert!(matches!(
        Reason::from(Stayed::NotAuthorized),
        Reason::NotAuthorized
    ));
    assert!(matches!(
        Reason::from(Stayed::Busy),
        Reason::PackageManagerBusy
    ));
    assert!(matches!(Reason::from(Stayed::Cancelled), Reason::Cancelled));
    assert!(matches!(
        Reason::from(Stayed::Changed(Changed::SnapActive)),
        Reason::Changed(Changed::SnapActive)
    ));
    assert!(matches!(
        Reason::from(Stayed::Failed(SystemRemoveError::StillInstalled)),
        Reason::Failed(RemoveError::System(SystemRemoveError::StillInstalled))
    ));
}
