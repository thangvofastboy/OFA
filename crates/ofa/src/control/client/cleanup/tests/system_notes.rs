use super::*;
use crate::cleanup::{SystemNote, SystemPart};

#[test]
fn unavailable_and_failed_system_groups_say_why() {
    let mut overview = Overview::new(&empty(), &[]);
    overview.system_notes = vec![
        SystemNote::NotLinux {
            part: SystemPart::AptCache,
        },
        SystemNote::MissingProgram {
            part: SystemPart::Snaps,
            program: "/usr/bin/snap".into(),
        },
        SystemNote::Failed {
            detail: "apt-mark could not list manual packages: broken\nline".into(),
            part: SystemPart::Packages,
        },
    ];
    let (text, _, json) = run(&State::Report {
        last_removal: None,
        report: Box::new(overview),
    });
    assert!(
        text.contains(
            "System groups not offered here:\n  apt package cache: only on Linux\n  old snap revisions: needs /usr/bin/snap\n  unused packages and old kernels: could not be read: apt-mark could not list manual packages: broken\\nline"
        ),
        "{text}"
    );
    let notes = &json["report"]["system_notes"];
    assert_eq!(notes[0]["status"], "not_linux");
    assert_eq!(notes[1]["status"], "missing_program");
    assert_eq!(notes[1]["part"], "snaps");
    assert_eq!(notes[2]["status"], "failed");
}

#[test]
fn no_note_prints_nothing_about_the_system_groups() {
    let (text, _, json) = run(&report(&empty(), None));
    assert!(!text.contains("not offered"), "{text}");
    assert_eq!(json["report"]["system_notes"], serde_json::json!([]));
}

#[test]
fn each_system_part_has_a_plain_name_in_a_note() {
    let mut overview = Overview::new(&empty(), &[]);
    overview.system_notes = [
        SystemPart::RotatedLogs,
        SystemPart::CrashReports,
        SystemPart::Coredumps,
        SystemPart::SnapdCache,
    ]
    .into_iter()
    .map(|part| SystemNote::NotLinux { part })
    .collect();
    let (text, ..) = run(&State::Report {
        last_removal: None,
        report: Box::new(overview),
    });
    for shown in [
        "rotated system logs: only on Linux",
        "crash reports: only on Linux",
        "core dumps: only on Linux",
        "snapd download cache: only on Linux",
    ] {
        assert!(text.contains(shown), "{text}");
    }
}
