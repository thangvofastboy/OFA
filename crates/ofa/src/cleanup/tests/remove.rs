// Some helpers serve only the Unix tests, which delete caches.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]
use super::*;
use crate::cleanup::{
    caches::{Caches, scan_root},
    docker::{Container, Docker, DockerItems, Environment, Image, Unavailable, Volume},
    remove::{
        Changed, Command, Item, Message, Outcome, Privileged, Reason, Selection, Target, Tools,
        confirmed, remove_with, verdict,
    },
    worktrees::{Kept, Prune, Worktree, WorktreeState, Worktrees, prune_preview},
};
use crate::merged_cleanup::{Candidate, Skip};
use crate::pull_request::{Origin, PullRequest, State, workspace_input};
use herdr_client::protocol::{AgentStatus, ClientShellSnapshot};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(super) const HOST: &str = "unix:///var/run/docker.sock";
const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn later() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

fn report(caches: Caches, docker: Docker, worktrees: Worktrees) -> Report {
    Report {
        caches,
        docker,
        home: Default::default(),
        system: Default::default(),
        worktrees,
    }
}

fn no_docker() -> Docker {
    Docker::Unavailable(Unavailable::NotInstalled)
}

/// A repository with a Cargo `target/` and a Node `node_modules/`, both
/// ignored, each holding a file, and their scanned report.
fn cached_repo() -> (tempfile::TempDir, PathBuf, Report) {
    let (temp, root) = repo();
    touch(&root, ".gitignore");
    fs::write(root.join(".gitignore"), "target/\nnode_modules/\n").unwrap();
    touch(&root, "Cargo.toml");
    touch(&root, "target/CACHEDIR.TAG");
    touch(&root, "target/debug/app");
    touch(&root, "package.json");
    touch(&root, "node_modules/left-pad/index.js");
    let found = scan_root(&root, None, later(), &|| false).unwrap().caches;
    assert_eq!(found.len(), 2, "{found:?}");
    let caches = Caches {
        found,
        ..Caches::default()
    };
    (
        temp,
        root,
        report(caches, no_docker(), Worktrees::default()),
    )
}

/// Every item whose target `pick` accepts.
fn pick(report: &Report, pick: impl Fn(&Target) -> bool) -> Vec<Item> {
    report
        .items()
        .into_iter()
        .filter(|item| pick(item.target()))
        .collect()
}

fn cache_named(name: &'static str) -> impl Fn(&Target) -> bool {
    move |target| matches!(target, Target::Cache(cache) if cache.path.ends_with(name))
}

pub(super) fn tools(docker: &Path) -> Tools<'_> {
    Tools {
        docker: docker.as_os_str(),
        environment: Environment::default(),
        system: no_system(),
    }
}

/// A machine with none of the administrator's programs.
pub(super) fn no_system() -> Privileged<'static> {
    Privileged {
        kill: crate::process::end,
        root: Path::new("/nonexistent/ofa-test-root"),
        timeout: Duration::from_secs(5),
    }
}

/// Removes `items` with no snapshot in play: caches, Docker, and prunes.
fn run(items: Vec<Item>, tools: Tools<'_>) -> Outcome {
    let selection = Selection::new(items, &crate::sidebar::layout_tests::snapshot(0), |_| {
        None::<&PullRequest>
    });
    remove_with(selection, tools, &AtomicBool::new(false), |_| {})
}

fn missing_docker() -> PathBuf {
    PathBuf::from("/nonexistent/ofa-test/docker")
}

fn only_changed(outcome: &Outcome) -> Vec<&Changed> {
    outcome
        .skipped
        .iter()
        .map(|skipped| match &skipped.reason {
            Reason::Changed(changed) => changed,
            other => panic!("{other:?}"),
        })
        .collect()
}

#[cfg(unix)]
#[test]
fn only_the_selected_cache_is_removed() {
    let (_temp, root, report) = cached_repo();
    let selected = pick(&report, cache_named("target"));
    let selection = Selection::new(
        selected.clone(),
        &crate::sidebar::layout_tests::snapshot(0),
        |_| None::<&PullRequest>,
    );
    let mut seen = Vec::new();
    let outcome = remove(selection, &AtomicBool::new(false), |message| {
        if let Message::Next { item, .. } = message {
            seen.push(item);
        }
    });
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    assert_eq!(outcome.done, selected);
    assert_eq!(seen, selected);
    assert!(!root.join("target").exists());
    assert!(root.join("node_modules/left-pad/index.js").is_file());
    assert!(root.join("Cargo.toml").is_file());
    assert!(outcome.freed.bytes > 0);
}

#[cfg(unix)]
#[test]
fn a_cache_that_became_a_link_is_not_followed() {
    let (temp, root, report) = cached_repo();
    let outside = temp.path().join("outside");
    touch(&outside, "keep.txt");
    fs::remove_dir_all(root.join("target")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("target")).unwrap();
    let outcome = run(
        pick(&report, cache_named("target")),
        tools(&missing_docker()),
    );
    assert!(outcome.done.is_empty());
    assert!(matches!(only_changed(&outcome)[..], [Changed::Link]));
    assert!(outside.join("keep.txt").is_file());
    assert!(fs::symlink_metadata(root.join("target")).is_ok());
}

#[cfg(unix)]
#[test]
fn a_link_inside_a_cache_is_removed_but_not_followed() {
    let (temp, root, report) = cached_repo();
    let outside = temp.path().join("outside");
    touch(&outside, "keep.txt");
    std::os::unix::fs::symlink(&outside, root.join("target/debug/linked")).unwrap();
    let outcome = run(
        pick(&report, cache_named("target")),
        tools(&missing_docker()),
    );
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    assert!(fs::symlink_metadata(root.join("target")).is_err());
    assert!(outside.join("keep.txt").is_file());
}

#[cfg(unix)]
#[test]
fn a_cache_now_tracked_is_skipped() {
    let (_temp, root, report) = cached_repo();
    git_in(&root, &["add", "-f", "target/CACHEDIR.TAG"]);
    let outcome = run(
        pick(&report, cache_named("target")),
        tools(&missing_docker()),
    );
    assert!(matches!(only_changed(&outcome)[..], [Changed::GitKeeps]));
    assert!(root.join("target/debug/app").is_file());
}

#[cfg(unix)]
#[test]
fn a_cache_moved_outside_the_root_is_skipped() {
    let (temp, root, _) = cached_repo();
    touch(&root, "web/package.json");
    fs::write(root.join(".gitignore"), "node_modules/\n").unwrap();
    touch(&root, "web/node_modules/x/index.js");
    let found = scan_root(&root, None, later(), &|| false).unwrap().caches;
    let report = report(
        Caches {
            found,
            ..Caches::default()
        },
        no_docker(),
        Worktrees::default(),
    );
    // `web` now leads out of the checkout.
    let outside = temp.path().join("elsewhere");
    fs::rename(root.join("web"), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("web")).unwrap();
    let outcome = run(
        pick(
            &report,
            |target| matches!(target, Target::Cache(cache) if cache.path.ends_with("web/node_modules")),
        ),
        tools(&missing_docker()),
    );
    assert!(matches!(only_changed(&outcome)[..], [Changed::Moved]));
    assert!(outside.join("node_modules/x/index.js").is_file());
}

#[cfg(unix)]
#[test]
fn a_cache_whose_marker_is_gone_or_that_is_gone_is_skipped() {
    let (_temp, root, report) = cached_repo();
    fs::remove_file(root.join("package.json")).unwrap();
    fs::remove_dir_all(root.join("target")).unwrap();
    let outcome = run(report.items(), tools(&missing_docker()));
    let mut changed = only_changed(&outcome);
    changed.sort_by_key(|changed| format!("{changed:?}"));
    assert!(matches!(changed[..], [Changed::Gone, Changed::MarkerGone]));
    assert!(root.join("node_modules/left-pad/index.js").is_file());
}

#[cfg(not(unix))]
#[test]
fn removing_a_cache_is_not_supported_here() {
    let (_temp, root, report) = cached_repo();
    let outcome = run(report.items(), tools(&missing_docker()));
    assert!(
        outcome
            .skipped
            .iter()
            .all(|skipped| matches!(skipped.reason, Reason::Unsupported))
    );
    assert!(root.join("target").is_dir());
}

#[cfg(unix)]
#[test]
fn cancelling_stops_between_items() {
    let (_temp, root, report) = cached_repo();
    let cancelled = AtomicBool::new(false);
    let mut seen: Vec<(usize, usize)> = Vec::new();
    let selection = Selection::new(
        report.items(),
        &crate::sidebar::layout_tests::snapshot(0),
        |_| None::<&PullRequest>,
    );
    let outcome = remove_with(selection, tools(&missing_docker()), &cancelled, |message| {
        let Message::Next { done, total, .. } = message else {
            return;
        };
        if done == 1 {
            cancelled.store(true, Ordering::Relaxed);
        }
        seen.push((done, total));
    });
    assert_eq!(outcome.done.len(), 1);
    let all = report.items();
    assert!(matches!(
        &outcome.skipped[..],
        [skipped] if matches!(skipped.reason, Reason::Cancelled) && skipped.item == all[1]
    ));
    // Caches are found in path order: `node_modules` first.
    assert!(!root.join("node_modules").exists());
    assert!(root.join("target/debug/app").is_file());
    assert_eq!(seen.first(), Some(&(0, 2)));
}

/// A stand-in Docker CLI that logs every call and lists what the files
/// beside it say is still dangling or stopped.
#[cfg(unix)]
pub(super) fn fake_docker(dir: &Path) -> PathBuf {
    let path = dir.join("docker");
    let dir = dir.display();
    let script = format!(
        r#"#!/bin/sh
echo "$*" >> "{dir}/log"
if [ "$1" = context ]; then echo {HOST}; exit 0; fi
case "$3 $4" in
  "image ls") cat "{dir}/images" ;;
  "image inspect") if grep -qx "$7" "{dir}/images"; then echo 0; else echo 1; fi ;;
  "container ls") cat "{dir}/containers" ;;
  "volume ls") cat "{dir}/volumes" ;;
  "image rm"|"container rm"|"volume rm"|"builder prune") ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#
    );
    crate::test_executable::write(&path, script, 0o700).unwrap();
    path
}

pub(super) fn docker_report() -> Report {
    let items = DockerItems {
        build_cache: Some(5),
        containers: vec![Container {
            age: None,
            id: "c1".into(),
            name: "web-db-1".into(),
            project: Some("web".into()),
        }],
        images: vec![
            Image {
                id: "sha256:aa".into(),
                size: Some(100),
            },
            Image {
                id: "sha256:bb".into(),
                size: Some(200),
            },
        ],
        volumes: vec![Volume {
            name: "pgdata".into(),
            size: Some(1000),
        }],
        ..DockerItems::default()
    };
    report(
        Caches::default(),
        Docker::Local {
            host: HOST.into(),
            items,
        },
        Worktrees::default(),
    )
}

#[cfg(unix)]
#[test]
fn docker_removes_by_id_on_the_scanned_host_and_skips_what_changed() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = fake_docker(temp.path());
    // `sha256:bb` was tagged since the scan; `rmi` would now delete a
    // named image.
    fs::write(temp.path().join("images"), "sha256:aa\n").unwrap();
    fs::write(
        temp.path().join("containers"),
        "c1\tweb-db-1\tweb\t2026-11-19 10:00:00 +0000 UTC\n",
    )
    .unwrap();
    fs::write(temp.path().join("volumes"), "pgdata\n").unwrap();
    let report = docker_report();
    let outcome = run(report.items(), tools(&docker));
    assert!(matches!(
        only_changed(&outcome)[..],
        [Changed::NoLongerDangling]
    ));
    assert_eq!(outcome.done.len(), 4, "{:?}", outcome.done);
    assert!(!outcome.freed.exact());
    let log = fs::read_to_string(temp.path().join("log")).unwrap();
    let calls: Vec<&str> = log.lines().collect();
    for call in &calls {
        assert!(
            call.starts_with("context ") || call.starts_with(&format!("--host {HOST} ")),
            "{call}"
        );
    }
    for removal in [
        "image rm sha256:aa",
        "container rm c1",
        "volume rm pgdata",
        "builder prune -f",
    ] {
        assert!(
            calls.iter().any(|call| call.ends_with(removal)),
            "{removal}: {calls:?}"
        );
    }
    assert!(!calls.iter().any(|call| call.ends_with("rm sha256:bb")));
}

#[cfg(unix)]
#[test]
fn a_stopped_container_that_started_and_a_used_volume_are_skipped() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = fake_docker(temp.path());
    fs::write(temp.path().join("images"), "").unwrap();
    fs::write(temp.path().join("containers"), "").unwrap();
    fs::write(temp.path().join("volumes"), "").unwrap();
    let report = docker_report();
    let outcome = run(
        pick(&report, |target| {
            matches!(target, Target::Container { .. } | Target::Volume { .. })
        }),
        tools(&docker),
    );
    let mut changed = only_changed(&outcome);
    changed.sort_by_key(|changed| format!("{changed:?}"));
    assert!(matches!(
        changed[..],
        [Changed::NoLongerDangling, Changed::NoLongerStopped]
    ));
    let log = fs::read_to_string(temp.path().join("log")).unwrap();
    assert!(!log.lines().any(|call| call.contains(" rm ")), "{log}");
}

#[cfg(unix)]
#[test]
fn another_endpoint_than_the_scanned_one_removes_nothing() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let docker = fake_docker(temp.path());
    let report = docker_report();
    let outcome = remove_with(
        Selection::new(
            report.items(),
            &crate::sidebar::layout_tests::snapshot(0),
            |_| None::<&PullRequest>,
        ),
        Tools {
            docker: docker.as_os_str(),
            environment: Environment {
                docker_host: Some("tcp://10.0.0.2:2375"),
                runtime_dir: None,
            },
            system: no_system(),
        },
        &AtomicBool::new(false),
        |_| {},
    );
    assert!(outcome.done.is_empty());
    assert!(
        only_changed(&outcome)
            .iter()
            .all(|changed| matches!(changed, Changed::Endpoint))
    );
    assert!(!temp.path().join("log").exists());
}

#[test]
fn no_destructive_command_forces_and_docker_ones_are_pinned_to_the_host() {
    assert!(!Command::ALL.is_empty());
    for command in Command::ALL {
        let args = command.args(HOST, "target");
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let options: Vec<&str> = words
            .iter()
            .copied()
            .filter(|word| word.starts_with('-'))
            .collect();
        let allowed: &[&str] = match command {
            Command::BuilderPrune => &["--host", "-f"],
            // No `-t`: the container's own stop timeout applies.
            Command::ContainerStop => &["--host"],
            Command::WorktreePrune => &["-c", "--no-optional-locks", "-C", "--verbose"],
            _ => &["--host"],
        };
        for option in &options {
            assert!(allowed.contains(option), "{option} in {words:?}");
        }
        if *command == Command::WorktreePrune {
            assert!(!words.contains(&"--dry-run"));
            continue;
        }
        assert_eq!(words[..2], ["--host", HOST], "{words:?}");
    }
}

#[test]
fn only_what_the_scan_offers_becomes_an_item() {
    let worktree = |workspace: &str, state| Worktree {
        focused: false,
        label: workspace.into(),
        number: Some(8),
        path: None,
        size: None,
        state,
        workspace: workspace.into(),
    };
    let worktrees = Worktrees {
        prune: vec![
            Prune {
                entries: vec!["worktrees/x: gone".into()],
                repo: "/repo/.git".into(),
            },
            Prune {
                entries: Vec::new(),
                repo: "/other/.git".into(),
            },
        ],
        workspaces: vec![
            worktree("removable", WorktreeState::Removable),
            worktree("dirty", WorktreeState::Kept(Kept::Skip(Skip::Dirty))),
            worktree("unknown", WorktreeState::NoPrData),
        ],
        ..Worktrees::default()
    };
    let items = report(
        Caches::default(),
        Docker::Remote {
            host: "tcp://10.0.0.2:2375".into(),
        },
        worktrees,
    )
    .items();
    assert_eq!(items.len(), 2, "{items:?}");
    assert!(items.iter().any(
        |item| matches!(item.target(), Target::Workspace(tree) if tree.workspace == "removable")
    ));
    assert!(
        items.iter().any(
            |item| matches!(item.target(), Target::Prune(prune) if prune.repo == "/repo/.git")
        )
    );
    // A Docker host only gives items when it is this machine's.
    let local = docker_report().items();
    assert!(local.iter().all(|item| match item.target() {
        Target::BuildCache { host, .. }
        | Target::Container { host, .. }
        | Target::Image { host, .. }
        | Target::Volume { host, .. } => host == HOST,
        _ => false,
    }));
}

#[test]
fn prune_runs_only_while_the_preview_still_holds() {
    let (temp, root) = repo();
    let stale = temp.path().join("stale");
    git_in(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "stale",
            stale.to_str().unwrap(),
        ],
    );
    fs::remove_dir_all(&stale).unwrap();
    let key = root.join(".git");
    let key = key.to_str().unwrap();
    let preview = prune_preview(key).unwrap();
    assert_eq!(preview.entries.len(), 1, "{preview:?}");
    let worktrees = Worktrees {
        prune: vec![preview],
        ..Worktrees::default()
    };
    let report = report(Caches::default(), no_docker(), worktrees);

    // Another worktree went stale since the preview: nothing is pruned.
    let other = temp.path().join("other");
    git_in(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            other.to_str().unwrap(),
        ],
    );
    let away = temp.path().join("away");
    fs::rename(&other, &away).unwrap();
    let outcome = run(report.items(), tools(&missing_docker()));
    assert!(matches!(only_changed(&outcome)[..], [Changed::Prune]));
    assert_eq!(prune_preview(key).unwrap().entries.len(), 2);

    fs::rename(&away, &other).unwrap();
    let outcome = run(report.items(), tools(&missing_docker()));
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    assert!(prune_preview(key).unwrap().entries.is_empty());
    assert!(other.is_dir());
}

pub(super) fn snapshot() -> ClientShellSnapshot {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(7);
    for workspace in &mut snapshot.workspaces {
        workspace.agent_status = AgentStatus::Idle;
    }
    snapshot
}

pub(super) fn merged() -> PullRequest {
    let mut pr = crate::pull_request::fixture().unwrap();
    pr.state = State::Merged;
    pr
}

fn candidate(snapshot: &ClientShellSnapshot, index: usize) -> Candidate {
    Candidate {
        workspace: snapshot.workspaces[index].workspace_id.clone(),
        input: workspace_input(&snapshot.workspaces[index], &Origin::Local).unwrap(),
        number: 8,
        head: HEAD.into(),
    }
}

fn clean() -> crate::merged_cleanup::Report {
    crate::merged_cleanup::Report {
        head: HEAD.into(),
        ..crate::merged_cleanup::Report::default()
    }
}

/// A report offering workspace `index` of [`snapshot`] as removable.
pub(super) fn workspace_report(
    snapshot: &ClientShellSnapshot,
    index: usize,
    number: u64,
) -> Report {
    let workspace = &snapshot.workspaces[index];
    let worktrees = Worktrees {
        workspaces: vec![Worktree {
            focused: false,
            label: workspace.label.clone(),
            number: Some(number),
            path: None,
            size: None,
            state: WorktreeState::Removable,
            workspace: workspace.workspace_id.clone(),
        }],
        ..Worktrees::default()
    };
    report(Caches::default(), no_docker(), worktrees)
}

#[test]
fn a_workspace_is_selected_only_while_its_merged_pull_request_is_the_scanned_one() {
    let snapshot = snapshot();
    let pr = merged();
    let selection = Selection::new(workspace_report(&snapshot, 4, 8).items(), &snapshot, |_| {
        Some(&pr)
    });
    assert!(matches!(
        selection.workspaces(),
        [job] if matches!(job.item().target(), Target::Workspace(tree) if tree.workspace == "w4")
    ));
    assert!(selection.skipped().is_empty());

    // Another pull request merged on the branch since the scan.
    let selection = Selection::new(workspace_report(&snapshot, 4, 9).items(), &snapshot, |_| {
        Some(&pr)
    });
    assert!(selection.workspaces().is_empty());
    assert!(matches!(
        selection.skipped(),
        [skipped] if matches!(skipped.reason, Reason::Changed(Changed::Workspace))
    ));
}

#[test]
fn the_send_is_decided_again_against_the_live_snapshot() {
    let snapshot = snapshot();
    let pr = merged();
    let selection = Selection::new(workspace_report(&snapshot, 4, 8).items(), &snapshot, |_| {
        Some(&pr)
    });
    let job = &selection.workspaces()[0];
    let live = candidate(&snapshot, 4);
    assert_eq!(
        verdict(job, Ok(clean()), true, &snapshot, Some(&live)).unwrap(),
        live
    );

    let refused = |report: crate::merged_cleanup::Report, snapshot: &ClientShellSnapshot| {
        verdict(job, Ok(report), true, snapshot, Some(&live)).unwrap_err()
    };
    let archive = crate::merged_cleanup::Report {
        archive: true,
        ..clean()
    };
    assert!(matches!(
        refused(archive, &snapshot),
        Reason::Kept(Skip::ArchiveScript)
    ));
    let dirty = crate::merged_cleanup::Report {
        dirty: true,
        ..clean()
    };
    assert!(matches!(
        refused(dirty, &snapshot),
        Reason::Kept(Skip::Dirty)
    ));

    let mut busy = snapshot.clone();
    busy.workspaces[4].agent_status = AgentStatus::Working;
    assert!(matches!(
        refused(clean(), &busy),
        Reason::Kept(Skip::AgentBusy)
    ));
    let mut focused = snapshot.clone();
    focused.focused_workspace_id = Some(snapshot.workspaces[4].workspace_id.clone());
    assert!(matches!(refused(clean(), &focused), Reason::Focused));
    let mut rebooted = snapshot.clone();
    rebooted.boot_id = "another-boot".into();
    assert!(matches!(
        refused(clean(), &rebooted),
        Reason::Changed(Changed::Boot)
    ));

    let moved = Candidate {
        head: "f".repeat(40),
        ..live.clone()
    };
    assert!(matches!(
        verdict(job, Ok(clean()), true, &snapshot, Some(&moved)),
        Err(Reason::Changed(Changed::Workspace))
    ));
    // The workspace's input resolves to another checkout than the scanned.
    assert!(matches!(
        verdict(job, Ok(clean()), false, &snapshot, Some(&live)),
        Err(Reason::Changed(Changed::Workspace))
    ));
    assert!(matches!(
        verdict(job, Ok(clean()), true, &snapshot, None),
        Err(Reason::Changed(Changed::Workspace))
    ));
    assert!(matches!(
        verdict(
            job,
            Err(crate::Error::StaleWorkspace),
            true,
            &snapshot,
            Some(&live)
        ),
        Err(Reason::Failed(_))
    ));
}

#[test]
fn a_removal_is_confirmed_only_by_a_snapshot_of_the_same_boot_without_it() {
    let snapshot = snapshot();
    let pr = merged();
    let selection = Selection::new(workspace_report(&snapshot, 4, 8).items(), &snapshot, |_| {
        Some(&pr)
    });
    let requested = selection.workspaces()[0].requested((0, 0), "gpui-1".into());
    assert_eq!(confirmed(&requested, &snapshot), Some(false));
    let mut gone = snapshot.clone();
    gone.workspaces.remove(4);
    assert_eq!(confirmed(&requested, &gone), Some(true));
    gone.boot_id = "another-boot".into();
    assert_eq!(confirmed(&requested, &gone), None);
}

#[test]
fn a_workspace_is_handed_back_to_be_probed_and_sent_one_at_a_time() {
    let snapshot = snapshot();
    let pr = merged();
    let selection = Selection::new(workspace_report(&snapshot, 4, 8).items(), &snapshot, |_| {
        Some(&pr)
    });
    let outcome = remove_with(
        selection,
        tools(&missing_docker()),
        &AtomicBool::new(false),
        |_| {},
    );
    assert!(outcome.done.is_empty() && outcome.skipped.is_empty());
    assert_eq!(outcome.freed.bytes, 0);
    let [job] = &outcome.workspaces[..] else {
        panic!("{:?}", outcome.workspaces);
    };
    // The fixture's checkout is not on this disk, so the probe fails and
    // the send would be refused.
    let probed = probe_workspace(job.clone(), &AtomicBool::new(false));
    assert!(probed.report.is_err());

    let cancelled = Selection::new(workspace_report(&snapshot, 4, 8).items(), &snapshot, |_| {
        Some(&pr)
    });
    let outcome = remove_with(
        cancelled,
        tools(&missing_docker()),
        &AtomicBool::new(true),
        |_| {},
    );
    assert!(outcome.workspaces.is_empty());
    assert!(matches!(
        &outcome.skipped[..],
        [skipped] if matches!(skipped.reason, Reason::Cancelled)
    ));
}

#[test]
fn a_workspace_must_still_resolve_to_the_scanned_checkout() {
    let (temp, root) = repo();
    let linked = temp.path().canonicalize().unwrap().join("linked");
    git_in(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            linked.to_str().unwrap(),
        ],
    );
    let mut snapshot = snapshot();
    let workspace = &mut snapshot.workspaces[4];
    workspace.new_workspace_cwd = linked.to_str().unwrap().into();
    workspace.branch = Some("feature".into());
    workspace.worktree.as_mut().unwrap().key = root.join(".git").to_str().unwrap().into();
    let pr = merged();
    let probe = |path: &Path| {
        let mut report = workspace_report(&snapshot, 4, 8);
        report.worktrees.workspaces[0].path = Some(path.to_path_buf());
        let selection = Selection::new(report.items(), &snapshot, |_| Some(&pr));
        let job = selection.workspaces()[0].clone();
        probe_workspace(job, &AtomicBool::new(false))
    };
    let same = probe(&linked);
    assert!(same.same_checkout, "{:?}", same.report);
    assert!(!probe(&root).same_checkout);
}
