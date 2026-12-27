//! `cleanup status` of a scan that ran on an SSH device: it names the
//! device in text and `--json`, leaves out this machine's groups, and lists
//! what the device may already have removed.
use super::*;
use crate::cleanup::{RunSummary, Stayed};

fn removed(unconfirmed: Vec<Stayed>) -> Removed {
    Removed {
        at_least: false,
        freed: Size {
            bytes: 2048,
            exact: true,
        },
        pending: 0,
        report: Some(RunSummary {
            more_unconfirmed: 2,
            unconfirmed,
            ..RunSummary::default()
        }),
        skipped: 1,
        up_to: false,
    }
}

fn device_report(removed: Option<Removed>) -> State {
    State::Report {
        last_removal: removed.map(Box::new),
        report: Box::new(Overview::of_device("user@b", false)),
    }
}

#[test]
fn a_device_s_report_names_it_and_not_this_machine_s_groups() {
    let gone = Stayed {
        name: "yarn cache".into(),
        reason: "the device did not say whether it removed it".into(),
    };
    let state = device_report(Some(removed(vec![gone])));
    let output = shown_status(&state, false, Some("user@b")).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(output.json["host"], serde_json::json!("user@b"));
    let text = &output.text;
    assert!(text.starts_with("SSH device user@b\n"), "{text}");
    assert!(!text.contains("not known to run on this machine"), "{text}");
    assert!(!text.contains("Worktrees"), "{text}");
    assert!(text.contains("Last removal freed"), "{text}");
    assert!(
        text.contains("May already be gone:\n  yarn cache: the device did not say whether it removed it\n  and 2 more"),
        "{text}"
    );
}

#[test]
fn a_device_s_scan_in_progress_names_it_too() {
    let output = shown_status(&State::Scanning { step: None }, false, Some("user@b")).unwrap();
    assert_eq!(output.text, "SSH device user@b\nScanning");
    assert_eq!(output.json["host"], serde_json::json!("user@b"));
    assert_eq!(output.status, exit::NOTHING);
}

#[test]
fn this_machine_s_report_names_no_device() {
    let output = shown_status(&report(&empty(), None), false, None).unwrap();
    assert!(output.json.get("host").is_none(), "{}", output.json);
    assert!(!output.text.contains("SSH device"));
}

#[test]
fn a_device_name_is_printed_without_its_control_characters() {
    let output = shown_status(&State::Closed, false, Some("user@b\u{1b}[2J")).unwrap();
    assert!(!output.text.contains('\u{1b}'), "{:?}", output.text);
}
