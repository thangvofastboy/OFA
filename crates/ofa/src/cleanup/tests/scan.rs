use super::*;
use crate::cleanup::{
    Kind,
    docker::{Docker, Unavailable},
    scan::{Input, Phase, distinct, parse_locate, scan_with},
    worktrees::WorktreeState,
};
use crate::pull_request::{PullRequest, State};
use std::sync::atomic::{AtomicBool, Ordering};

fn merged() -> PullRequest {
    let mut pr = crate::pull_request::fixture().unwrap();
    pr.state = State::Merged;
    pr
}

#[test]
fn the_input_splits_merged_candidates_from_worktrees_never_looked_up() {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(7);
    snapshot.focused_workspace_id = Some("w4".into());
    let pr = merged();
    let looked_up = |input: &crate::pull_request::Input| input.branch == "worktree/sidebar-child";
    let input = Input::new(
        &snapshot,
        |input| looked_up(input).then_some(&pr),
        looked_up,
    );
    // Workspace 4 is merged; 5 was never looked up; 3 is the main checkout.
    assert_eq!(input.jobs.len(), 1);
    assert_eq!(input.jobs[0].candidate.workspace, "w4");
    assert!(input.jobs[0].focused);
    assert_eq!(input.no_pr_data.len(), 1);
    assert_eq!(input.no_pr_data[0].workspace, "w5");
    assert_eq!(input.no_pr_data[0].state, WorktreeState::NoPrData);
    // One repository, with the branch of every workspace in it.
    assert_eq!(input.repositories.len(), 1);
    assert_eq!(input.repositories[0].branches.len(), 3);
    assert!(input.directories.iter().all(|dir| dir.is_absolute()));

    // Looked up with no pull request is not "no PR data".
    let none = Input::new(&snapshot, |_| None::<&PullRequest>, |_| true);
    assert!(none.jobs.is_empty() && none.no_pr_data.is_empty());
}

#[test]
fn checkouts_are_scanned_once_however_they_are_named() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("a")).unwrap();
    let missing = root.join("missing");
    let roots = distinct(vec![
        root.join("a"),
        root.join("a/../a"),
        missing.clone(),
        missing.clone(),
    ]);
    assert_eq!(roots, [root.join("a"), missing]);
}

#[test]
fn locating_a_directory_needs_both_absolute_lines() {
    assert_eq!(
        parse_locate("/src/app/.git\n/src/app\n"),
        Some(("/src/app/.git".into(), PathBuf::from("/src/app")))
    );
    assert_eq!(parse_locate(".git\n/src/app\n"), None);
    assert_eq!(parse_locate("/src/app/.git\n"), None);
}

#[test]
fn a_plain_folder_workspace_finds_its_repositorys_worktrees_and_caches() {
    let (temp, root) = repo();
    let base = temp.path().canonicalize().unwrap();
    fs::write(root.join(".gitignore"), "target/\n").unwrap();
    touch(&root, "Cargo.toml");
    git_in(&root, &["add", ".gitignore", "Cargo.toml"]);
    git_in(&root, &["commit", "-q", "-m", "crate"]);
    touch(&root, "target/CACHEDIR.TAG");
    // A worktree made by hand, which no workspace is on.
    let hand = base.join("hand");
    git_in(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "hand",
            hand.to_str().unwrap(),
        ],
    );
    touch(&hand, "target/CACHEDIR.TAG");
    // A worktree whose directory was deleted: its metadata is stale.
    let gone = base.join("gone");
    git_in(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "gone",
            gone.to_str().unwrap(),
        ],
    );
    fs::remove_dir_all(&gone).unwrap();

    // The workspace has no worktree metadata, only its directory.
    let input = Input {
        directories: vec![root.join("src")],
        ..Input::default()
    };
    fs::create_dir(root.join("src")).unwrap();
    let mut steps = Vec::new();
    let report = scan_with(
        &input,
        &AtomicBool::new(false),
        |step| steps.push(step),
        || Ok(Docker::Unavailable(Unavailable::NotInstalled)),
        |_| Ok(Default::default()),
        |_| crate::cleanup::home::Home::default(),
        |_, _, _| Ok(()),
    )
    .unwrap();

    let unmanaged = &report.worktrees.unmanaged;
    let path = |dir: &PathBuf| dir.to_str().unwrap().to_owned();
    let find = |dir: &PathBuf| unmanaged.iter().find(|entry| entry.path == path(dir));
    assert_eq!(unmanaged.len(), 2, "{unmanaged:?}");
    assert!(find(&gone).unwrap().prunable.is_some());
    assert!(find(&hand).unwrap().prunable.is_none());
    assert_eq!(report.worktrees.prune.len(), 1);
    assert_eq!(report.worktrees.prune[0].entries.len(), 1);
    assert!(
        report.worktrees.failed.is_empty(),
        "{:?}",
        report.worktrees.failed
    );
    // Each checkout's own cache, the main one's found once.
    let mut caches: Vec<_> = report
        .caches
        .found
        .iter()
        .map(|cache| (cache.path.clone(), cache.kind))
        .collect();
    caches.sort_by(|left, right| left.0.cmp(&right.0));
    let mut expected = vec![
        (root.join("target"), Kind::Cargo),
        (hand.join("target"), Kind::Cargo),
    ];
    expected.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(caches, expected);
    assert!(matches!(
        report.docker,
        Docker::Unavailable(Unavailable::NotInstalled)
    ));
    // Progress moves through the groups in order.
    let phases: Vec<Phase> = steps.iter().map(|step| step.phase).collect();
    assert_eq!(phases.first(), Some(&Phase::Worktrees));
    assert_eq!(phases.last(), Some(&Phase::Docker));
    assert!(phases.contains(&Phase::Caches));
    // The drawer's bar fills across `Phase::STEPPED`, in its order.
    let order = |phase| Phase::STEPPED.iter().position(|stepped| *stepped == phase);
    assert!(
        phases.iter().all(|phase| order(*phase).is_some()),
        "{phases:?}"
    );
    assert!(phases.is_sorted_by_key(|phase| order(*phase)), "{phases:?}");
    assert!(steps.iter().all(|step| step.done < step.total));
    // Nothing was pruned.
    assert!(root.join(".git/worktrees/gone").exists());

    let cancelled = scan_with(
        &input,
        &AtomicBool::new(true),
        |_| {},
        || panic!("Docker is not scanned once cancelled"),
        |_| panic!("the system groups are not scanned once cancelled"),
        |_| panic!("the home groups are not scanned once cancelled"),
        |_, _, _| panic!("the home folder is not walked once cancelled"),
    );
    assert!(matches!(cancelled, Err(Error::Cancelled)));
}

#[test]
fn cancelling_while_the_scan_runs_reaches_it_through_the_shared_flag() {
    let (_temp, root) = repo();
    let input = Input {
        directories: vec![root],
        ..Input::default()
    };
    let flag = AtomicBool::new(false);
    let result = scan_with(
        &input,
        &flag,
        |step| {
            if step.phase == Phase::Caches {
                flag.store(true, Ordering::Relaxed);
            }
        },
        || panic!("Docker is not scanned once cancelled"),
        |_| panic!("the system groups are not scanned once cancelled"),
        |_| panic!("the home groups are not scanned once cancelled"),
        |_, _, _| panic!("the home folder is not walked once cancelled"),
    );
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[test]
fn the_home_walk_follows_the_checkouts_and_sees_their_caches() {
    let (_temp, root) = repo();
    fs::write(root.join(".gitignore"), "target/\n").unwrap();
    touch(&root, "Cargo.toml");
    touch(&root, "target/CACHEDIR.TAG");
    let input = Input {
        directories: vec![root.clone()],
        ..Input::default()
    };
    let mut steps = Vec::new();
    let mut walked = None;
    let report = scan_with(
        &input,
        &AtomicBool::new(false),
        |step| steps.push(step),
        || Ok(Docker::Unavailable(Unavailable::NotInstalled)),
        |_| Ok(Default::default()),
        |_| crate::cleanup::home::Home::default(),
        |roots, caches, progress| {
            walked = Some((roots.to_vec(), caches.found.len()));
            caches.found[0].busy = true;
            progress(0, 2);
            progress(1, 2);
            Ok(())
        },
    )
    .unwrap();
    let (roots, found) = walked.unwrap();
    assert_eq!(roots, vec![root.clone()]);
    assert_eq!(found, 1, "the checkouts' caches come first");
    assert!(report.caches.found[0].busy);
    let caches: Vec<(usize, usize)> = steps
        .iter()
        .filter(|step| step.phase == Phase::Caches)
        .map(|step| (step.done, step.total))
        .collect();
    assert_eq!(caches, [(0, 1), (1, 3), (2, 3)]);

    let result = scan_with(
        &input,
        &AtomicBool::new(false),
        |_| {},
        || panic!("Docker is not scanned once the walk is cancelled"),
        |_| panic!("the system groups are not scanned once the walk is cancelled"),
        |_| panic!("the home groups are not scanned once the walk is cancelled"),
        |_, _, _| Err(Error::Cancelled),
    );
    assert!(matches!(result, Err(Error::Cancelled)));
}
