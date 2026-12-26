#![allow(clippy::unwrap_used)]
use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

mod ai_pick;
mod artifacts;
mod bounds;
#[cfg(target_os = "linux")]
mod cache_mounts;
mod caches;
mod caps;
mod docker;
#[cfg(unix)]
mod docker_desktop;
mod docker_df;
mod git_env;
#[cfg(target_os = "linux")]
mod home;
mod home_checkout;
#[cfg(target_os = "linux")]
mod home_race;
#[cfg(target_os = "linux")]
mod home_remove;
#[cfg(target_os = "linux")]
mod home_rows;
mod overview;
#[cfg(unix)]
mod pathspec;
mod polkit;
mod polkit_v4;
mod progress;
mod remote_target;
mod remove;
mod remove_artifacts;
mod remove_dispatch;
mod remove_lists;
mod report;
#[cfg(target_os = "linux")]
mod root_flow;
#[cfg(target_os = "linux")]
mod running_endpoint;
mod running_wire;
mod scan;
mod scan_docker;
mod system_args;
#[cfg(target_os = "linux")]
mod system_args_remove;
#[cfg(target_os = "linux")]
mod system_freed;
mod system_parse;
#[cfg(target_os = "linux")]
mod tmp_rules;
mod wire;
mod wire_groups;
mod wire_starting;
mod worktrees;

/// A file at `path` under `root`, with its parent directories.
fn touch(root: &Path, path: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"x").unwrap();
}

/// Git in `dir`, which must succeed; for building fixtures only.
fn git_in(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// A new repository with one commit, in a private temp directory.
fn repo() -> (tempfile::TempDir, PathBuf) {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("repo");
    fs::create_dir(&root).unwrap();
    git_in(&root, &["init", "-q", "-b", "main"]);
    git_in(&root, &["commit", "-q", "--allow-empty", "-m", "start"]);
    (temp, root)
}

#[test]
fn no_command_the_scan_runs_can_remove_or_prune() {
    use super::{caches, docker, scan, worktrees};
    let host = "unix:///var/run/docker.sock";
    let images = [docker::Image {
        id: "sha256:0".into(),
        size: None,
    }];
    let mut runs: Vec<Vec<String>> = vec![
        docker::context_args(),
        docker::version_args(host),
        docker::images_args(host),
        docker::image_sizes_args(host, &images),
        docker::containers_args(host),
        docker::df_args(host),
        docker::volumes_args(host),
        docker::df_verbose_args(host),
    ];
    let git_runs: [&[&str]; 5] = [
        &worktrees::list_args(),
        &worktrees::prune_args(),
        &caches::check_ignore_args(),
        &caches::ls_files_args(&["target"]),
        &scan::locate_args(),
    ];
    for args in git_runs {
        runs.push(
            git_args("/repo", args)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        );
    }
    for args in &runs {
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        for forbidden in [
            "rm", "rmi", "remove", "delete", "clean", "kill", "stop", "add", "commit", "checkout",
            "reset",
        ] {
            assert!(!words.contains(&forbidden), "{forbidden} in {words:?}");
        }
        if words.contains(&"prune") {
            assert!(
                words.contains(&"--dry-run"),
                "prune without --dry-run: {words:?}"
            );
        }
    }
    // Git never takes optional locks or starts a file monitor.
    for args in runs
        .iter()
        .filter(|args| args.iter().any(|arg| arg == "--no-optional-locks"))
    {
        assert!(args.iter().any(|arg| arg == "core.fsmonitor=false"));
    }
}

#[test]
fn the_artifact_table_names_each_directory_once_and_merged_cleanup_reads_rebuildable() {
    let names: Vec<&str> = ARTIFACTS.iter().map(|(name, _)| *name).collect();
    for (index, name) in names.iter().enumerate() {
        assert!(!names[..index].contains(name), "{name} twice");
    }
    for name in REBUILDABLE {
        assert!(rebuildable(name));
        assert!(names.contains(name), "{name} has no kind");
    }
    assert!(!rebuildable(".env"));
    for kind in wire_groups::KINDS {
        assert!(ARTIFACTS.iter().any(|(_, known)| known == kind), "{kind:?}");
    }
    assert!(!crate::merged_cleanup::keeps_ignored_files(
        "!! target/\n!! web/node_modules/\n"
    ));
    assert!(crate::merged_cleanup::keeps_ignored_files("!! .env\n"));
}
