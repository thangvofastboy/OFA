#![cfg(unix)]

use crate::dependencies::tools::{self, Missing, Need, TOOLS, missing, on_path};
use std::{ffi::OsString, fs, os::unix::fs::PermissionsExt, path::PathBuf};

/// A `PATH` of one fresh directory holding the named programs.
fn path_with(label: &str, programs: &[&str]) -> (OsString, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ofa-tools-{label}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for name in programs {
        let file = dir.join(name);
        fs::write(&file, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    (dir.clone().into_os_string(), dir)
}

fn find<'a>(all: &'a [Missing], id: &str) -> &'a Missing {
    all.iter().find(|tool| tool.id == id).unwrap()
}

#[test]
fn a_program_on_path_is_found_and_one_that_is_not_executable_is_not() {
    let (path, dir) = path_with("exec", &["git"]);
    let plain = dir.join("ssh");
    fs::write(&plain, "x").unwrap();
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(on_path("git", &path));
    assert!(!on_path("ssh", &path));
    assert!(!on_path("nvim", &path));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn only_what_is_absent_is_reported() {
    let (path, dir) = path_with("absent", &["git", "ssh"]);
    let all = missing(&path);
    assert!(all.iter().all(|tool| tool.id != "git" && tool.id != "ssh"));
    assert!(all.iter().any(|tool| tool.id == "herdr"));
    assert_eq!(all.len(), TOOLS.len() - 2);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn herdr_and_git_are_required_and_the_rest_are_not() {
    let (path, dir) = path_with("need", &[]);
    let all = missing(&path);
    for tool in &all {
        let required = matches!(tool.id, "herdr" | "git");
        assert_eq!(tool.need == Need::Required, required, "{}", tool.id);
    }
    fs::remove_dir_all(dir).ok();
}

#[test]
fn the_package_manager_on_path_picks_the_command() {
    let (path, dir) = path_with("apt", &["apt-get"]);
    let all = missing(&path);
    assert_eq!(
        find(&all, "git").command.as_deref(),
        Some("sudo apt-get install -y git")
    );
    assert_eq!(
        find(&all, "ssh").command.as_deref(),
        Some("sudo apt-get install -y openssh-client")
    );
    // Apt carries no glab and Herdr has no apt package.
    assert_eq!(find(&all, "glab").command, None);
    assert_eq!(find(&all, "herdr").command, None);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn homebrew_goes_first_because_it_needs_no_sudo() {
    let (path, dir) = path_with("brew", &["apt-get", "brew"]);
    let all = missing(&path);
    assert_eq!(
        find(&all, "git").command.as_deref(),
        Some("brew install git")
    );
    assert_eq!(
        find(&all, "herdr").command.as_deref(),
        Some("brew install herdr")
    );
    fs::remove_dir_all(dir).ok();
}

#[test]
fn a_tool_without_a_package_falls_back_to_its_installer_when_curl_exists() {
    let (with_curl, a) = path_with("curl", &["curl"]);
    let (without, b) = path_with("nocurl", &[]);
    assert_eq!(
        find(&missing(&with_curl), "claude").command.as_deref(),
        Some("curl -fsSL https://claude.ai/install.sh | bash")
    );
    assert_eq!(find(&missing(&without), "claude").command, None);
    assert!(find(&missing(&without), "claude").url.is_some());
    fs::remove_dir_all(a).ok();
    fs::remove_dir_all(b).ok();
}

#[test]
fn tool_ids_are_unique_and_every_tool_has_a_way_to_install() {
    let mut ids: Vec<&str> = TOOLS.iter().map(|tool| tool.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), TOOLS.len());
    let (path, dir) = path_with("ways", &["brew", "curl"]);
    for tool in missing(&path) {
        assert!(tool.command.is_some() || tool.url.is_some(), "{}", tool.id);
    }
    fs::remove_dir_all(dir).ok();
}

#[test]
fn installed_plugins_are_left_out_and_the_command_adds_then_installs() {
    let installed = vec![
        "e2e-dashboard@e2e-dashboard".to_owned(),
        "other@x".to_owned(),
    ];
    let all = tools::missing_plugins(&installed, true);
    assert!(all.iter().all(|tool| tool.id != "plugin-e2e-dashboard"));
    assert_eq!(all.len(), tools::RECOMMENDED.len() - 1);
    let swap = find(&all, "plugin-profile-swap");
    assert_eq!(
        swap.command.as_deref(),
        Some(
            "claude plugin marketplace add thangvofastboy/claude-swap; \
             claude plugin install profile-swap@claude-swap"
        )
    );
    assert!(swap.url.is_some());
}

#[test]
fn without_claude_a_plugin_offers_only_its_page() {
    let all = tools::missing_plugins(&[], false);
    assert_eq!(all.len(), tools::RECOMMENDED.len());
    assert!(
        all.iter()
            .all(|tool| tool.command.is_none() && tool.url.is_some())
    );
}

#[test]
fn plugin_ids_do_not_collide_with_tool_ids() {
    for plugin in tools::RECOMMENDED {
        assert!(TOOLS.iter().all(|tool| tool.id != plugin.id));
        assert!(plugin.id.starts_with("plugin-"));
    }
}
