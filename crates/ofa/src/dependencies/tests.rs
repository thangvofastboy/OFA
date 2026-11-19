#![allow(clippy::unwrap_used)]

use super::*;

mod tools;
mod updates;

#[test]
fn a_higher_release_is_newer_and_an_equal_one_is_not() {
    assert!(is_newer("0.9.6", "0.9.5"));
    assert!(is_newer("0.10.0", "0.9.5"));
    assert!(is_newer("v1.0", "0.9.5"));
    assert!(!is_newer("0.9.5", "0.9.5"));
    assert!(!is_newer("0.9.4", "0.9.5"));
}

#[test]
fn unreadable_versions_offer_nothing() {
    assert!(!is_newer("", "0.9.5"));
    assert!(!is_newer("latest", "0.9.5"));
    assert!(!is_newer("1.x.0", "0.9.5"));
}

#[test]
fn detail_shows_the_last_stderr_line_bounded() {
    let output = Output {
        status: std::process::ExitStatus::default(),
        stdout: Vec::new(),
        truncated: false,
        stderr: format!("starting\n{}\n\n", "x".repeat(400)).into_bytes(),
    };
    let text = detail(&output);
    assert_eq!(text.len(), DETAIL_LIMIT);
    assert!(text.chars().all(|c| c == 'x'));
}

#[test]
fn an_empty_stderr_says_so() {
    let output = Output {
        status: std::process::ExitStatus::default(),
        stdout: Vec::new(),
        truncated: false,
        stderr: Vec::new(),
    };
    assert_eq!(detail(&output), "exited without a message");
}

#[test]
fn plugin_ids_are_read_from_the_cli_listing() {
    let listing = br#"[{"id":"claude-mem@thedotmack","version":"14.0.1"},{"id":"superpowers@claude-plugins-official"}]"#;
    let plugins: Vec<Plugin> = serde_json::from_slice(listing).unwrap();
    let ids: Vec<String> = plugins.into_iter().map(|plugin| plugin.id).collect();
    assert_eq!(
        ids,
        [
            "claude-mem@thedotmack",
            "superpowers@claude-plugins-official"
        ]
    );
}

#[test]
fn account_synced_plugins_are_not_updated() {
    assert!(updatable("ponytail@ponytail"));
    assert!(!updatable("backend-toolkit@synced"));
}
