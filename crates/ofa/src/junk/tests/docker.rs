//! Which running containers no open project uses, over a fake disk: the
//! fake knows which folders hold `.git` and refuses to read outside
//! `$HOME`, so a walk out of it fails the test.
use crate::{
    cleanup::{DockerContainer, DockerLabels, DockerUnit},
    junk::docker::{Disk, Facts, Found, JunkUnit, MAX_UNITS, Skipped, find, live_disk, still_junk},
};
use chrono::{DateTime, Duration as Elapsed, Utc};
use std::path::{Path, PathBuf};

const HOME: &str = "/home/me";
const REPO: &str = "/home/me/code/shop";

fn now() -> DateTime<Utc> {
    "2026-12-29T12:00:00Z".parse().unwrap()
}

fn container(n: usize, dir: &str, up: Elapsed) -> DockerContainer {
    DockerContainer {
        auto_remove: false,
        id: format!("{n:064x}"),
        labels: DockerLabels {
            project: Some("shop".into()),
            working_dir: Some(dir.into()),
            ..DockerLabels::default()
        },
        name: format!("shop-{n}"),
        network_mode: "bridge".into(),
        open_stdin: false,
        pid: 42,
        restart_policy: "no".into(),
        started_at: now() - up,
    }
}

fn unit(dir: &str, up: Elapsed) -> DockerUnit {
    DockerUnit {
        containers: vec![container(0, dir, up), container(1, dir, up)],
        project: Some("shop".into()),
        working_dir: Some(dir.into()),
    }
}

/// A compose folder in `infra/` of the work tree `REPO`, up two hours.
fn infra() -> DockerUnit {
    unit("/home/me/code/shop/infra", Elapsed::hours(2))
}

struct World {
    daemons_seen: bool,
    gits: Vec<&'static str>,
    keep: Vec<String>,
    panes: Vec<PathBuf>,
    tasks: Vec<PathBuf>,
}

impl World {
    fn new() -> Self {
        Self {
            daemons_seen: true,
            gits: vec![REPO],
            keep: Vec::new(),
            panes: vec![PathBuf::from("/home/me/notes")],
            tasks: Vec::new(),
        }
    }

    fn facts(&self) -> Facts<'_> {
        Facts {
            daemons_seen: self.daemons_seen,
            home: Path::new(HOME),
            keep: &self.keep,
            now: now(),
            panes: &self.panes,
            tasks: &self.tasks,
        }
    }

    fn disk(&self) -> Disk<impl Fn(&Path) -> bool + '_, impl Fn(&Path) -> PathBuf> {
        Disk {
            has_git: |folder: &Path| {
                assert!(folder.starts_with(HOME), "read outside home: {folder:?}");
                self.gits.iter().any(|git| folder == Path::new(git))
            },
            resolve: |folder: &Path| {
                assert!(
                    folder.starts_with(HOME),
                    "resolved outside home: {folder:?}"
                );
                folder.to_path_buf()
            },
        }
    }

    fn find(&self, units: &[DockerUnit]) -> Result<Found, Skipped> {
        find(units, &self.facts(), &self.disk())
    }

    fn roots(&self, units: &[DockerUnit]) -> Vec<PathBuf> {
        let found = self.find(units).expect("judged");
        found.units.into_iter().map(|junk| junk.root).collect()
    }
}

#[test]
fn a_unit_no_pane_uses_is_junk_by_its_work_tree_top() {
    let world = World::new();
    assert_eq!(world.roots(&[infra()]), [PathBuf::from(REPO)]);
}

/// A monorepo with compose in `infra/` and a pane at the repo root is open.
#[test]
fn a_pane_anywhere_in_the_work_tree_keeps_it() {
    for pane in [
        REPO,
        "/home/me/code/shop/web/src",
        "/home/me/code/shop/infra",
    ] {
        let mut world = World::new();
        world.panes.push(PathBuf::from(pane));
        assert!(world.roots(&[infra()]).is_empty(), "{pane}");
    }
}

/// The outermost work tree counts: a pane in the superproject keeps a unit
/// of its submodule.
#[test]
fn the_outermost_work_tree_is_the_project() {
    let mut world = World::new();
    world.gits.push("/home/me/code/shop/infra");
    assert_eq!(world.roots(&[infra()]), [PathBuf::from(REPO)]);
    world.panes.push(PathBuf::from(REPO));
    assert!(world.roots(&[infra()]).is_empty());
}

#[test]
fn outside_a_work_tree_the_folder_itself_is_the_project() {
    let mut world = World::new();
    world.gits.clear();
    assert_eq!(
        world.roots(&[infra()]),
        [PathBuf::from("/home/me/code/shop/infra")]
    );
    world.panes.push(PathBuf::from(REPO));
    assert_eq!(
        world.roots(&[infra()]).len(),
        1,
        "a pane above is not in it"
    );
}

/// Home and `/` would be decided by a pane anywhere, so they keep it; a
/// folder outside home is judged as it is, never read.
#[test]
fn home_and_root_keep_it_and_outside_home_is_not_read() {
    let world = World::new();
    for dir in [HOME, "/", "/home"] {
        assert!(
            world.roots(&[unit(dir, Elapsed::hours(2))]).is_empty(),
            "{dir}"
        );
    }
    assert_eq!(
        world.roots(&[unit("/srv/shop", Elapsed::hours(2))]),
        [PathBuf::from("/srv/shop")]
    );
}

#[test]
fn a_young_unit_or_one_started_in_the_future_is_kept() {
    let world = World::new();
    for up in [Elapsed::minutes(29), Elapsed::minutes(-5)] {
        assert!(world.roots(&[unit(REPO, up)]).is_empty(), "{up}");
    }
    assert_eq!(world.roots(&[unit(REPO, Elapsed::minutes(30))]).len(), 1);
}

/// One young member keeps the whole unit.
#[test]
fn the_youngest_member_decides_the_uptime() {
    let world = World::new();
    let mut shop = infra();
    shop.containers[1].started_at = now() - Elapsed::minutes(5);
    assert!(world.roots(&[shop]).is_empty());
}

#[test]
fn kept_labels_names_and_wanted_up_members_keep_it() {
    let changes: [fn(&mut DockerContainer); 5] = [
        |c| c.labels.keep = true,
        |c| c.labels.testcontainers = true,
        |c| c.auto_remove = true,
        |c| c.restart_policy = "unless-stopped".into(),
        |c| c.open_stdin = true,
    ];
    let world = World::new();
    for change in changes {
        let mut shop = infra();
        change(&mut shop.containers[1]);
        assert!(world.roots(&[shop]).is_empty());
    }
    let mut world = World::new();
    world.keep.push("shop".into());
    assert!(world.roots(&[infra()]).is_empty());
}

#[test]
fn no_known_folder_keeps_it() {
    let world = World::new();
    for dir in [None, Some("relative/shop"), Some("/home/me/code/../shop")] {
        let mut shop = infra();
        shop.working_dir = dir.map(str::to_owned);
        assert!(world.roots(&[shop]).is_empty(), "{dir:?}");
    }
}

#[test]
fn an_open_task_worktree_inside_or_around_the_project_keeps_it() {
    for task in ["/home/me/code/shop/.worktrees/t1", REPO, "/home/me/code"] {
        let mut world = World::new();
        world.tasks.push(PathBuf::from(task));
        assert!(world.roots(&[infra()]).is_empty(), "{task}");
    }
}

#[test]
fn an_unconnected_daemon_skips_docker_for_the_run() {
    let mut world = World::new();
    world.daemons_seen = false;
    assert_eq!(world.find(&[infra()]), Err(Skipped::UnconnectedDaemon));
}

#[test]
fn past_the_cap_the_youngest_units_are_left() {
    let units: Vec<DockerUnit> = (0..MAX_UNITS + 2)
        .map(|n| {
            let hours = i64::try_from(n).unwrap() + 1;
            unit(&format!("/srv/app{n}"), Elapsed::hours(hours))
        })
        .collect();
    let found = World::new().find(&units).unwrap();
    assert_eq!(found.capped, 2);
    let kept: Vec<&str> = found
        .units
        .iter()
        .map(|junk| junk.unit.working_dir.as_deref().unwrap())
        .collect();
    let oldest: Vec<String> = (2..MAX_UNITS + 2)
        .rev()
        .map(|n| format!("/srv/app{n}"))
        .collect();
    assert_eq!(kept, oldest);
}

/// Right before the stop: still junk by the same root, and not once a pane
/// opens in it, a daemon disconnects or its root moves.
#[test]
fn still_junk_reads_the_facts_again() {
    let world = World::new();
    let found = world.find(&[infra()]).unwrap();
    let [JunkUnit { root, unit }] = &found.units[..] else {
        panic!("one unit: {found:?}");
    };
    assert!(still_junk(unit, root, &world.facts(), &world.disk()));

    let mut opened = World::new();
    opened.panes.push(PathBuf::from("/home/me/code/shop/api"));
    assert!(!still_junk(unit, root, &opened.facts(), &opened.disk()));

    let mut detached = World::new();
    detached.daemons_seen = false;
    assert!(!still_junk(unit, root, &detached.facts(), &detached.disk()));

    let mut moved = World::new();
    moved.gits.clear();
    assert!(!still_junk(unit, root, &moved.facts(), &moved.disk()));
}

/// The live disk finds a `.git` entry, file or folder, and resolves links,
/// keeping a missing folder as given.
#[test]
fn the_live_disk_finds_work_trees_and_resolves_links() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir_all(repo.join("infra")).unwrap();
    std::fs::write(repo.join(".git"), "gitdir: elsewhere").unwrap();
    std::os::unix::fs::symlink(&repo, temp.path().join("link")).unwrap();
    let disk = live_disk();
    assert!((disk.has_git)(&repo));
    assert!(!(disk.has_git)(&repo.join("infra")));
    let real = std::fs::canonicalize(&repo).unwrap();
    assert_eq!((disk.resolve)(&temp.path().join("link")), real);
    let missing = temp.path().join("gone");
    assert_eq!((disk.resolve)(&missing), missing);
}
