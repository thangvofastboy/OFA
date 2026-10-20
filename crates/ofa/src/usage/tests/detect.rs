#![allow(clippy::unwrap_used)]

use super::super::{detect, registry};
use std::fs;

#[test]
fn every_marker_names_a_real_provider() {
    let ids: Vec<&str> = registry::all().map(|provider| provider.id()).collect();
    for marker in detect::marker_ids() {
        assert!(ids.contains(&marker), "{marker} is not a provider");
    }
}

#[test]
fn a_provider_is_installed_when_its_folder_exists() {
    let home = std::env::temp_dir().join(format!("ofa-detect-{}", std::process::id()));
    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::create_dir_all(home.join(".local/share/opencode")).unwrap();
    assert!(detect::installed(&home, "codex"));
    assert!(detect::installed(&home, "opencode"));
    assert!(detect::installed(&home, "opencodego"));
    assert!(!detect::installed(&home, "gemini"));
    // A file where the folder should be does not count, and neither does an unknown id.
    fs::write(home.join(".gemini"), "x").unwrap();
    assert!(!detect::installed(&home, "gemini"));
    assert!(!detect::installed(&home, "no-such-provider"));
    fs::remove_dir_all(home).ok();
}
