use super::*;
use crate::cleanup::system::{
    self, APT_GET, APT_MARK, Absent, DPKG, FIND, JOURNALCTL, PKEXEC, SNAP, UNAME, apt_manual_args,
    apt_simulate_args, journal_usage_args, kernel_release_args, snap_list_args,
};

/// Every argument list the system scan runs, with its program.
fn previews() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        (APT_GET, apt_simulate_args().to_vec()),
        (APT_MARK, apt_manual_args().to_vec()),
        (SNAP, snap_list_args().to_vec()),
        (JOURNALCTL, journal_usage_args().to_vec()),
        (UNAME, kernel_release_args().to_vec()),
    ]
}

#[test]
fn every_system_preview_is_read_only() {
    for (program, args) in previews() {
        assert!(Path::new(program).is_absolute(), "{program}");
        assert_ne!(program, PKEXEC);
        assert_ne!(program, DPKG);
        for forbidden in [
            "clean",
            "autoclean",
            "purge",
            "install",
            "remove",
            "refresh",
            "disable",
            "auto",
            "manual",
            "hold",
            "unhold",
            "--rotate",
            "--flush",
            "--vacuum-size",
            "--vacuum-time",
            "--vacuum-files",
            "-y",
            "--yes",
        ] {
            assert!(
                !args.contains(&forbidden),
                "{forbidden} in {program} {args:?}"
            );
        }
        assert!(
            !args.iter().any(|arg| arg.starts_with("--vacuum")),
            "{program} {args:?}"
        );
        // apt-get only ever simulates; apt-mark only shows.
        if program == APT_GET {
            assert_eq!(args.first(), Some(&"--simulate"), "{args:?}");
        }
        if program == APT_MARK {
            assert!(args.iter().all(|arg| arg.starts_with("show")), "{args:?}");
        }
    }
}

#[test]
fn a_machine_that_is_not_linux_has_every_group_unavailable_and_runs_nothing() {
    let mut steps = Vec::new();
    let found = system::scan_with(None, &mut |step| steps.push(step), &|| false).unwrap();
    assert_eq!(found.unavailable.len(), system::Part::ALL.len());
    assert!(
        found
            .unavailable
            .iter()
            .all(|(_, absent)| *absent == Absent::NotLinux)
    );
    assert_eq!(found.unavailable.len(), system::Part::ALL.len());
    assert!(found.found.is_empty());
    assert!(found.failed.is_empty());
    assert!(steps.is_empty());
}

#[cfg(not(target_os = "linux"))]
#[test]
fn only_linux_has_system_groups() {
    let found = system::scan(&mut |_| {}, &|| false).unwrap();
    assert_eq!(found.unavailable.len(), system::Part::ALL.len());
}

/// A stand-in machine at `root`: each program logs its name and arguments
/// to `run.log`, and its environment to `env.log`, and prints a fixture.
#[cfg(unix)]
fn machine(root: &Path, programs: &[&str]) -> PathBuf {
    let log = root.join("run.log");
    for program in programs {
        let output = match *program {
            APT_GET => {
                "NOTE: This is only a simulation!\nRemv libold1 [1.0]\nRemv linux-image-6.8.0-40-generic [6.8.0-40.40]\nRemv linux-image-6.8.0-45-generic [6.8.0-45.45]\nRemv handmade [1]\n"
            }
            APT_MARK => "handmade\n",
            UNAME => "6.8.0-45-generic\n",
            SNAP => {
                "Name Version Rev Tracking Publisher Notes\ncore20 1 1974 latest/stable canonical** base,disabled\ncore20 2 2015 latest/stable canonical** base\n"
            }
            JOURNALCTL => "Archived and active journals take up 300.0M in the file system.\n",
            _ => "",
        };
        let path = root.join(program.trim_start_matches('/'));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let script = format!(
            "#!/bin/sh\necho \"{program} $*\" >> '{log}'\necho \"$PATH|$LC_ALL|$HOME|$(pwd)\" >> '{env}'\nprintf '%s' '{output}'\n",
            log = log.display(),
            env = root.join("env.log").display(),
        );
        crate::test_executable::write(&path, script, 0o700).unwrap();
    }
    log
}

#[cfg(unix)]
const ALL: &[&str] = &[
    APT_GET, APT_MARK, DPKG, FIND, JOURNALCTL, PKEXEC, SNAP, UNAME,
];

#[cfg(unix)]
#[test]
fn the_scan_previews_every_group_with_the_read_only_arguments_only() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let log = machine(root, ALL);
    let archives = root.join("var/cache/apt/archives");
    fs::create_dir_all(&archives).unwrap();
    fs::write(archives.join("a.deb"), [0; 12]).unwrap();
    let snaps = root.join("var/lib/snapd/snaps");
    fs::create_dir_all(&snaps).unwrap();
    fs::write(snaps.join("core20_1974.snap"), [0; 7]).unwrap();

    let mut steps = Vec::new();
    let found = system::scan_with(Some(root), &mut |step| steps.push(step), &|| false).unwrap();

    assert!(found.failed.is_empty(), "{:?}", found.failed);
    assert!(found.unavailable.is_empty(), "{:?}", found.unavailable);
    let exact = |bytes| Some(Size { bytes, exact: true });
    let lines: Vec<(ItemKind, String, Option<Size>)> = found
        .found
        .iter()
        .map(|entry| (entry.kind(), entry.name(), entry.size()))
        .collect();
    // No journal directory to measure: journalctl's figure, freed up to.
    let reclaimable = (300 * 1024 * 1024) - system::JOURNAL_KEEP;
    assert_eq!(
        lines,
        [
            (ItemKind::AptCache, String::new(), exact(12)),
            (ItemKind::AptPackage, "libold1".to_owned(), None),
            (
                ItemKind::AptPackage,
                "linux-image-6.8.0-40-generic".to_owned(),
                None
            ),
            (ItemKind::SnapRevision, "core20 1974".to_owned(), exact(7)),
            (
                ItemKind::Journal,
                String::new(),
                Some(Size {
                    bytes: reclaimable,
                    exact: false
                })
            ),
        ]
    );
    assert!(
        steps
            .iter()
            .all(|step| step.phase == Phase::System && step.done < step.total)
    );
    assert_eq!(steps.len(), system::Part::ALL.len());

    let mut ran: Vec<String> = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    ran.sort();
    let mut expected: Vec<String> = previews()
        .into_iter()
        .map(|(program, args)| format!("{program} {}", args.join(" ")))
        .collect();
    expected.sort();
    // Exactly the read-only previews, once each: never pkexec or dpkg.
    assert_eq!(ran, expected);
    // Nothing inherited: a fixed PATH, untranslated, no HOME, run in `/`.
    let environments = fs::read_to_string(root.join("env.log")).unwrap();
    for environment in environments.lines() {
        assert_eq!(environment, "/usr/sbin:/usr/bin:/sbin:/bin|C||/");
    }
}

#[cfg(unix)]
#[test]
fn the_journal_is_measured_from_its_files_before_journalctl_is_asked() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let log = machine(root, &[PKEXEC, JOURNALCTL]);
    let machine_dir = root.join("var/log/journal/0123");
    fs::create_dir_all(&machine_dir).unwrap();
    fs::write(machine_dir.join("system.journal"), [1; 4096]).unwrap();
    let found = system::scan_with(Some(root), &mut |_| {}, &|| false).unwrap();
    // Far under the size kept: nothing to free, and journalctl never ran.
    assert!(found.failed.is_empty(), "{:?}", found.failed);
    assert!(found.found.is_empty(), "{:?}", found.found);
    assert!(!log.exists());
}

#[cfg(unix)]
#[test]
fn an_unlistable_journal_directory_falls_back_to_journalctl() {
    use std::os::unix::fs::PermissionsExt;
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let log = machine(root, &[PKEXEC, JOURNALCTL]);
    let machine_dir = root.join("var/log/journal/0123");
    fs::create_dir_all(&machine_dir).unwrap();
    fs::set_permissions(&machine_dir, fs::Permissions::from_mode(0o000)).unwrap();
    // Root lists anything, so only an unprivileged run can see the refusal.
    let refused = fs::read_dir(&machine_dir).is_err();
    let found = system::scan_with(Some(root), &mut |_| {}, &|| false).unwrap();
    fs::set_permissions(&machine_dir, fs::Permissions::from_mode(0o700)).unwrap();
    if refused {
        assert_eq!(
            fs::read_to_string(&log).unwrap(),
            format!("{JOURNALCTL} --disk-usage\n")
        );
        assert_eq!(
            found.found,
            [system::Entry::Journal(
                300 * 1024 * 1024 - system::JOURNAL_KEEP
            )]
        );
    }
}

#[cfg(unix)]
#[test]
fn a_group_whose_program_is_missing_is_unavailable_and_without_pkexec_none_is_available() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let log = machine(
        root,
        &[APT_GET, APT_MARK, DPKG, FIND, JOURNALCTL, PKEXEC, UNAME],
    );
    let found = system::scan_with(Some(root), &mut |_| {}, &|| false).unwrap();
    assert_eq!(
        found.unavailable,
        [(system::Part::Snaps, Absent::Program(SNAP))]
    );
    // The apt cache directory is missing: that preview fails alone.
    assert!(matches!(
        found.failed.as_slice(),
        [(system::Part::AptCache, system::Error::Read { .. })]
    ));
    assert!(
        found
            .found
            .iter()
            .any(|entry| entry.kind() == ItemKind::AptPackage)
    );

    fs::remove_file(root.join(PKEXEC.trim_start_matches('/'))).unwrap();
    fs::remove_file(&log).unwrap();
    let found = system::scan_with(Some(root), &mut |_| {}, &|| false).unwrap();
    assert_eq!(found.unavailable.len(), system::Part::ALL.len());
    assert!(
        found
            .unavailable
            .iter()
            .all(|(_, absent)| *absent == Absent::Program(PKEXEC))
    );
    assert!(found.found.is_empty());
    assert!(!log.exists(), "nothing runs without pkexec");
}

#[cfg(unix)]
#[test]
fn a_failing_preview_offers_nothing_of_its_group() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    machine(root, ALL);
    // apt-mark failing must not offer packages that may be manual.
    crate::test_executable::write(
        root.join(APT_MARK.trim_start_matches('/')),
        "#!/bin/sh\necho broken >&2\nexit 1\n",
        0o700,
    )
    .unwrap();
    // A program that is not executable is not there.
    fs::set_permissions(
        root.join(SNAP.trim_start_matches('/')),
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .unwrap();
    let found = system::scan_with(Some(root), &mut |_| {}, &|| false).unwrap();
    assert!(
        found.failed.iter().any(|(part, error)| *part == system::Part::Packages
            && matches!(
                error,
                system::Error::Failed { program: "apt-mark", details, .. } if details.contains("broken")
            )),
        "{:?}",
        found.failed
    );
    assert!(
        found
            .found
            .iter()
            .all(|entry| entry.kind() != ItemKind::AptPackage)
    );
    assert!(
        found
            .unavailable
            .contains(&(system::Part::Snaps, Absent::Program(SNAP)))
    );
    assert!(
        found
            .found
            .iter()
            .any(|entry| entry.kind() == ItemKind::Journal)
    );
}

#[cfg(unix)]
#[test]
fn a_cancelled_scan_runs_nothing_more() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let log = machine(root, ALL);
    let result = system::scan_with(Some(root), &mut |_: Step| {}, &|| true);
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(!log.exists());

    // Cancelled once the first program ran: the next one never starts.
    let result = system::scan_with(Some(root), &mut |_: Step| {}, &|| log.exists());
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        format!("{APT_GET} --simulate autoremove\n")
    );
}

#[test]
fn unavailable_and_failed_system_groups_are_noted_in_the_overview() {
    let found = system::System {
        failed: vec![(
            system::Part::Packages,
            system::Error::Run {
                program: "apt-get",
                operation: "simulate autoremove",
                source: crate::process::Error::TimedOut,
            },
        )],
        unavailable: vec![
            (system::Part::Snaps, Absent::Program(SNAP)),
            (system::Part::Journal, Absent::NotLinux),
        ],
        ..system::System::default()
    };
    let report = Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: found,
        worktrees: Default::default(),
    };
    let overview = Overview::new(&report, &[]);
    assert_eq!(
        overview.system_notes,
        [
            SystemNote::MissingProgram {
                part: system::Part::Snaps,
                program: SNAP.to_owned(),
            },
            SystemNote::NotLinux {
                part: system::Part::Journal,
            },
            SystemNote::Failed {
                detail: "apt-get could not simulate autoremove: the program did not finish in time"
                    .to_owned(),
                part: system::Part::Packages,
            },
        ]
    );
    assert!(overview.system.incomplete);
}

#[test]
fn system_entries_name_themselves_for_the_overview_and_the_removal() {
    let entry = system::Entry::Snap(system::Snap {
        name: "core20".into(),
        revision: "1974".into(),
        size: Some(9),
    });
    let line = entry.line();
    assert_eq!(line.kind, ItemKind::SnapRevision);
    assert_eq!(line.name, "core20 1974");
    assert_eq!(
        line.size,
        Some(Size {
            bytes: 9,
            exact: true
        })
    );
    let package = system::Entry::Package(system::Package {
        kernel: false,
        name: "libold1".into(),
    });
    assert_eq!(package.line().size, None);
    // What the journal frees is a bound: only archived files go.
    assert_eq!(
        system::Entry::Journal(5).size(),
        Some(Size {
            bytes: 5,
            exact: false
        })
    );
}
