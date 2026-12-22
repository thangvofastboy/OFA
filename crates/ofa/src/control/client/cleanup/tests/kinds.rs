use super::*;
use crate::cleanup::{CacheLine, EntryLine, Group, Total};

fn removing(kind: ItemKind, name: &str, command: Option<&str>) -> String {
    run(&State::Removing {
        command: command.map(str::to_owned),
        current: Some(ItemRef {
            kind,
            name: name.into(),
        }),
        done: 0,
        stage: RemovalStage::Items,
        total: 2,
    })
    .0
}

#[test]
fn each_new_kind_is_named_in_the_removing_line() {
    for (kind, name, shown) in [
        (ItemKind::AppCache, "thumbnails", "app cache thumbnails"),
        (ItemKind::AptCache, "", "apt package cache"),
        (
            ItemKind::AptPackage,
            "linux-image-6.1.0-9",
            "package linux-image-6.1.0-9",
        ),
        (ItemKind::DevCache, "npm", "dev tool cache npm"),
        (ItemKind::Coredump, "", "core dumps"),
        (ItemKind::CrashReport, "", "crash reports"),
        (ItemKind::IdeCache, "VS Code", "IDE cache VS Code"),
        (ItemKind::Journal, "", "system journal"),
        (ItemKind::RotatedLogs, "", "rotated system logs"),
        (ItemKind::SnapdCache, "", "snapd download cache"),
        (ItemKind::SnapUserData, "firefox", "snap data firefox"),
        (ItemKind::UserLog, "/home/u/app.log", "log /home/u/app.log"),
        (
            ItemKind::SnapRevision,
            "core22 1380",
            "old snap revision core22 1380",
        ),
        (ItemKind::TempEntry, "/tmp/old", "old temp entry /tmp/old"),
        (ItemKind::Trash, "", "Trash"),
    ] {
        let text = removing(kind, name, None);
        assert!(
            text.ends_with(&format!(", now {shown}")),
            "{kind:?}: {text}"
        );
    }
}

#[test]
fn the_removing_line_shows_the_command_that_runs() {
    let text = removing(
        ItemKind::Image,
        "sha256:aa",
        Some("docker --host unix:///run/d.sock image rm sha256:aa"),
    );
    assert_eq!(
        text,
        "Removing 0 of 2 done, now image sha256:aa, running: \
         docker --host unix:///run/d.sock image rm sha256:aa"
    );
    let text = removing(ItemKind::Image, "sha256:aa", None);
    assert!(!text.contains("running"), "{text}");
}

#[test]
fn the_home_and_system_phases_are_named_while_scanning() {
    for (phase, shown) in [
        (Phase::Home, "Scanning your caches and temp files (1/2)"),
        (
            Phase::System,
            "Scanning system caches, packages and logs (1/2)",
        ),
    ] {
        let state = State::Scanning {
            step: Some(Step {
                done: 0,
                phase,
                total: 2,
            }),
        };
        assert_eq!(run(&state).0, shown);
    }
}

#[test]
fn empty_home_and_system_groups_print_nothing() {
    for found in [empty(), something()] {
        let (text, _, json) = run(&report(&found, None));
        assert!(!text.contains("Your caches"), "{text}");
        assert!(!text.contains("System caches"), "{text}");
        assert_eq!(json["report"]["home"]["count"], 0);
        assert_eq!(json["report"]["system"]["count"], 0);
    }
}

#[test]
fn a_home_or_system_group_with_lines_prints_them() {
    let group = |kind, name: &str| Group {
        count: 1,
        incomplete: false,
        lines: vec![EntryLine {
            kind,
            name: name.into(),
            size: Some(Size {
                bytes: 2 << 20,
                exact: true,
            }),
        }],
        total: Some(Total {
            at_least: false,
            bytes: 2 << 20,
            up_to: true,
        }),
        truncated: false,
    };
    let mut overview = Overview::new(&empty(), &[]);
    overview.home = group(ItemKind::DevCache, "npm");
    overview.system = group(ItemKind::Journal, "");
    // As the scan sends it: the journal's size is never exact.
    overview.system.lines[0].size = Some(Size {
        bytes: 2 << 20,
        exact: false,
    });
    let (text, ..) = run(&State::Report {
        last_removal: None,
        report: Box::new(overview),
    });
    assert!(
        text.contains(
            "Your caches and temp files: 1 found, up to 2.0 MiB\n  dev tool cache npm (up to 2.0 MiB)"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "System caches, packages and logs: 1 found, up to 2.0 MiB\n  system journal (up to 2.0 MiB)"
        ),
        "{text}"
    );
}

#[test]
fn a_line_break_in_a_name_or_command_cannot_split_the_output() {
    let text = removing(ItemKind::TempEntry, "/tmp/a\nb", Some("rm '/tmp/a\r\nb'"));
    assert!(!text.contains(['\n', '\r']), "{text:?}");
    assert!(text.contains(r"old temp entry /tmp/a\nb"), "{text}");
    assert!(text.contains(r"running: rm '/tmp/a\r\nb'"), "{text}");

    let mut overview = Overview::new(&empty(), &[]);
    overview.home = Group {
        count: 1,
        incomplete: false,
        lines: vec![EntryLine {
            kind: ItemKind::Trash,
            name: "x\nNothing to clean up.".into(),
            size: None,
        }],
        total: None,
        truncated: false,
    };
    let (text, ..) = run(&State::Report {
        last_removal: None,
        report: Box::new(overview),
    });
    assert!(text.contains(r"Trash x\nNothing to clean up."), "{text}");
    // The report's own line, once: the name made no line of its own.
    let own = text.lines().filter(|line| *line == "Nothing to clean up.");
    assert_eq!(own.count(), 1, "{text}");
}

#[test]
fn a_failure_message_and_bidi_overrides_are_escaped() {
    let failed = State::Failed {
        message: Some("git said\nNothing to clean up.".into()),
        reason: FailureKind::ScanFailed,
    };
    let (text, ..) = run(&failed);
    assert!(!text.contains('\n'), "{text:?}");
    assert!(text.ends_with(r"git said\nNothing to clean up."), "{text}");

    let text = removing(ItemKind::TempEntry, "/tmp/\u{202E}txt.exe", None);
    assert!(!text.contains('\u{202E}'), "{text:?}");
    assert!(text.ends_with(r"/tmp/\u{202e}txt.exe"), "{text}");
}

#[test]
fn the_last_removal_says_which_way_its_total_may_be_off() {
    let text = |at_least, up_to, exact| {
        run(&State::Report {
            last_removal: Some(Box::new(Removed {
                at_least,
                freed: Size {
                    bytes: 2 << 20,
                    exact,
                },
                pending: 0,
                report: None,
                skipped: 0,
                up_to,
            })),
            report: Box::new(Overview::new(&empty(), &[])),
        })
        .0
    };
    let says = |text: String, freed: &str| {
        assert!(
            text.contains(&format!("Last removal freed {freed};")),
            "{text}"
        );
    };
    says(text(false, true, false), "up to 2.0 MiB");
    says(text(true, false, false), "\u{2265} 2.0 MiB");
    says(text(true, true, false), "\u{2248} 2.0 MiB");
    says(text(false, false, true), "2.0 MiB");
    // An older app sends no bound: an inexact total was a lower one.
    says(text(false, false, false), "\u{2265} 2.0 MiB");
}

#[test]
fn a_group_total_with_both_bounds_is_an_estimate() {
    let mut overview = Overview::new(&empty(), &[]);
    overview.home = Group {
        count: 1,
        incomplete: true,
        lines: vec![EntryLine {
            kind: ItemKind::DevCache,
            name: "npm".into(),
            size: Some(Size {
                bytes: 2 << 20,
                exact: true,
            }),
        }],
        total: Some(Total {
            at_least: true,
            bytes: 2 << 20,
            up_to: true,
        }),
        truncated: false,
    };
    let (text, ..) = run(&State::Report {
        last_removal: None,
        report: Box::new(overview),
    });
    assert!(
        text.contains("Your caches and temp files: 1 found, \u{2248} 2.0 MiB"),
        "{text}"
    );
}

#[test]
fn a_build_cache_outside_a_repository_says_so() {
    let line = |outside_repo, open| CacheLine {
        kind: crate::cleanup::Kind::Node,
        open,
        outside_repo,
        path: "/home/u/x/node_modules".into(),
        size: Size {
            bytes: 2 << 20,
            exact: true,
        },
    };
    let shown = |lines| {
        let mut overview = Overview::new(&empty(), &[]);
        overview.caches = Group {
            count: 1,
            incomplete: false,
            lines,
            total: None,
            truncated: false,
        };
        run(&State::Report {
            last_removal: None,
            report: Box::new(overview),
        })
        .0
    };
    let text = shown(vec![line(true, false)]);
    assert!(
        text.contains("/home/u/x/node_modules (2.0 MiB, not in a Git repository)"),
        "{text}"
    );
    let text = shown(vec![line(true, true)]);
    assert!(
        text.contains("(2.0 MiB, not in a Git repository, you are in it)"),
        "{text}"
    );
    let text = shown(vec![line(false, false)]);
    assert!(!text.contains("Git repository"), "{text}");
}
