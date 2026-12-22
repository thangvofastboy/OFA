//! The fourth helper: the sweeps' fixed `find` lines, their flags, and
//! that a bad word stops the helper before anything is swept.
use crate::cleanup::{
    polkit::{
        HELPER_PATH, HELPER_VERSION, Ops, batch_args, helper_script, inline_batch_script,
        remembered_command_lines, rules_js, sweep_flag,
    },
    system::{
        FIND, Part,
        sweep::{sweep_dir, sweep_find_args},
    },
};

const SWEEPS: [Part; 4] = [
    Part::RotatedLogs,
    Part::CrashReports,
    Part::Coredumps,
    Part::SnapdCache,
];

/// The line the helper should run for `part`, built here apart from the
/// helper's own quoting: no argument holds a quote.
fn expected_line(part: Part) -> String {
    let args = sweep_find_args(part, sweep_dir(part).unwrap()).unwrap();
    let words: Vec<String> = args.iter().map(|arg| format!("'{arg}'")).collect();
    format!("{FIND} {}", words.join(" "))
}

#[test]
fn the_helper_is_the_fifth_version() {
    // V5: a rotated log's `.N` follows a name, not an address's digits.
    assert_eq!(HELPER_VERSION, "# OFA-CLEANUP-HELPER-V5");
    assert!(helper_script().starts_with(&format!("#!/bin/sh\n{HELPER_VERSION}\n")));
}

#[test]
fn the_script_runs_each_generated_line_guarded_after_every_word_was_read() {
    let script = helper_script();
    // One pinned by hand, so the generator cannot drift with its test.
    assert_eq!(
        expected_line(Part::CrashReports),
        "/usr/bin/find '/var/crash' '-xdev' '-mindepth' '1' '-maxdepth' '1' '-type' 'f' '(' '-name' '*.crash' '-o' '-name' '*.upload' '-o' '-name' '*.uploaded' ')' '-delete'"
    );
    let loop_end = script.find("    esac\ndone\n").unwrap();
    for part in SWEEPS {
        let line = expected_line(part);
        let at = script.find(&line).unwrap_or_else(|| panic!("{line}"));
        assert_eq!(script.matches(&line).count(), 1, "{line}");
        let guard = format!("if root_dir '{}'; then\n", sweep_dir(part).unwrap());
        let guarded = script.find(&guard).unwrap_or_else(|| panic!("{guard}"));
        assert!(loop_end < guarded && guarded < at, "{part:?}");
        // Its flag only sets a variable, inside the loop.
        let flag = sweep_flag(part).unwrap();
        let arm = script
            .find(&format!("        {flag})\n            shift\n"))
            .unwrap();
        assert!(arm < loop_end, "{flag}");
    }
    assert_eq!(script.matches(FIND).count(), SWEEPS.len());
    assert_eq!(script.matches("'-delete'").count(), SWEEPS.len());
    assert!(script.contains("rc=3"));
}

#[test]
fn batch_args_puts_the_sweeps_last_and_refuses_a_part_that_is_not_one() {
    assert_eq!(
        batch_args(&Ops {
            apt_clean: true,
            sweeps: &SWEEPS,
            ..Ops::default()
        })
        .unwrap(),
        [
            "--apt-clean",
            "--rotated-logs",
            "--crash-reports",
            "--coredumps",
            "--snapd-cache"
        ]
    );
    for part in [Part::AptCache, Part::Packages, Part::Snaps, Part::Journal] {
        assert_eq!(sweep_flag(part), None);
        assert_eq!(
            batch_args(&Ops {
                sweeps: &[Part::RotatedLogs, part],
                ..Ops::default()
            }),
            None
        );
    }
}

#[test]
fn no_sweep_runs_without_the_password() {
    let js = rules_js("thang").unwrap();
    for part in SWEEPS {
        let flag = sweep_flag(part).unwrap();
        assert!(
            remembered_command_lines()
                .iter()
                .all(|line| line.starts_with(HELPER_PATH) && !line.contains(flag)),
            "{flag}"
        );
        assert!(!js.contains(flag), "{flag}");
    }
}

#[cfg(unix)]
#[test]
fn the_script_parses() {
    let status = std::process::Command::new("/bin/sh")
        .args(["-n", "-c", helper_script()])
        .status()
        .unwrap();
    assert!(status.success());
}

/// Only words that end the helper with 2 before anything runs: never a
/// valid command line, which would sweep this machine.
#[cfg(unix)]
#[test]
fn an_unknown_word_or_an_argument_after_a_sweep_flag_exits_2_first() {
    for args in [
        &["--bogus"][..],
        &["--rotated-logs", "extra"],
        &["--crash-reports", "--coredumps", "/var/crash"],
        &["--snapd-cache", "--rotated-logs=1"],
        &["--coredumps", ""],
    ] {
        let status = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(inline_batch_script())
            .arg("ofa-cleanup-helper")
            .args(args)
            .env_clear()
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(2), "{args:?}");
    }
}
