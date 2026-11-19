use super::*;
use crate::{
    cleanup::{Phase, Step},
    merged_cleanup::Skip,
    progress::Progress,
};

fn lines(group: &rows::Group) -> Vec<&str> {
    group.lines.iter().map(|line| line.label.as_str()).collect()
}

#[test]
fn a_total_is_a_lower_bound_when_any_size_is_or_anything_is_missing() {
    let mut exact = rows::Total::default();
    exact.add(Some(CacheSize::Exact(2048)));
    assert_eq!(exact.text(), "2.0 KiB");

    let mut bound = exact;
    bound.add(Some(CacheSize::AtLeast(1024)));
    assert_eq!(bound.text(), "\u{2265} 3.0 KiB");

    let mut unknown = rows::Total::default();
    unknown.add(None);
    assert!(unknown.at_least);
}

#[test]
fn an_unfinished_cache_scan_is_flagged_not_passed_off_as_complete() {
    let mut scanned = report(Docker::Unavailable(Unavailable::NotInstalled));
    scanned
        .caches
        .found
        .push(cache("/w/app", "target", CacheSize::Exact(4096)));
    let clean = rows::groups(&scanned, &[]);
    let caches = only(&clean, rows::Kind::Caches);
    assert_eq!(caches.total.unwrap().text(), "4.0 KiB");
    assert!(caches.notes.is_empty());

    scanned.caches.incomplete.push(PathBuf::from("/w/big"));
    let cut = rows::groups(&scanned, &[]);
    let caches = only(&cut, rows::Kind::Caches);
    assert_eq!(caches.total.unwrap().text(), "\u{2265} 4.0 KiB");
    assert_eq!(caches.notes.len(), 1);
    assert!(caches.notes[0].contains("/w/big"));
}

#[test]
fn a_checkout_with_a_pane_inside_is_marked_open_and_a_sibling_prefix_is_not() {
    let mut scanned = report(Docker::Unavailable(Unavailable::NotInstalled));
    scanned
        .caches
        .found
        .push(cache("/w/app", "target", CacheSize::Exact(1)));
    scanned
        .caches
        .found
        .push(cache("/w/app-2", "target", CacheSize::Exact(1)));
    let open = [PathBuf::from("/w/app/crates/x")];
    let groups = rows::groups(&scanned, &open);
    let caches = only(&groups, rows::Kind::Caches);
    assert_eq!(
        caches
            .lines
            .iter()
            .map(|line| line.open)
            .collect::<Vec<_>>(),
        [true, false]
    );
}

#[test]
fn a_kept_worktree_says_why_and_is_not_counted() {
    let mut scanned = report(Docker::Unavailable(Unavailable::NotInstalled));
    let trees = &mut scanned.worktrees.workspaces;
    trees.push(removable("done", "/w/done"));
    trees.push(kept("dirty", "/w/dirty", Kept::Skip(Skip::Dirty)));
    trees.push(kept("moved", "/w/moved", Kept::Skip(Skip::HeadMoved)));
    trees.push(worktree("new", "/w/new", WorktreeState::NoPrData));
    let groups = rows::groups(&scanned, &[PathBuf::from("/w/dirty")]);
    let group = only(&groups, rows::Kind::Worktrees);
    assert_eq!(lines(group), ["done", "dirty", "moved", "new"]);
    assert_eq!(group.total.unwrap().text(), "\u{2265} 1.0 MiB");
    let reasons: Vec<_> = group
        .lines
        .iter()
        .map(|line| line.reason.clone().unwrap())
        .collect();
    assert_eq!(
        reasons.len(),
        reasons.iter().collect::<HashSet<_>>().len(),
        "each state has its own reason: {reasons:?}"
    );
    assert_eq!(
        group.lines.iter().map(|line| line.open).collect::<Vec<_>>(),
        [false, true, false, false]
    );
}

#[test]
fn a_worktree_without_a_workspace_is_listed_only() {
    let mut scanned = report(Docker::Unavailable(Unavailable::NotInstalled));
    scanned.worktrees.unmanaged.push(fixtures::Unmanaged {
        branch: Some("old".into()),
        detached: false,
        locked: false,
        path: "/w/old".into(),
        prunable: None,
        repo: "/w/.git".into(),
        size: Some(CacheSize::AtLeast(10)),
    });
    let groups = rows::groups(&scanned, &[]);
    let group = only(&groups, rows::Kind::Worktrees);
    assert_eq!(lines(group), ["/w/old (old)"]);
    // Listed, never counted: P1 removes nothing.
    assert_eq!(group.total.unwrap().bytes, 0);
    assert_eq!(group.lines[0].size.as_deref(), Some("\u{2265} 10 B"));
}

#[test]
fn docker_elsewhere_or_down_is_explained_without_a_total() {
    for docker in [
        Docker::Remote {
            host: "tcp://build:2375".into(),
        },
        Docker::Unavailable(Unavailable::NotInstalled),
        Docker::Unavailable(Unavailable::NotResponding("permission denied".into())),
    ] {
        let groups = rows::groups(&report(docker), &[]);
        let group = only(&groups, rows::Kind::Docker);
        assert_eq!(group.total, None);
        assert!(group.lines.is_empty());
        assert!(!group.notes.is_empty());
    }
    let groups = rows::groups(
        &report(Docker::Remote {
            host: "tcp://build:2375".into(),
        }),
        &[],
    );
    assert!(only(&groups, rows::Kind::Docker).notes[0].contains("tcp://build:2375"));
}

#[test]
fn docker_items_each_have_a_reason_and_the_sized_ones_are_counted() {
    let items = DockerItems {
        build_cache: Some(1024),
        containers: vec![fixtures::Container {
            age: Some(Duration::from_secs(3 * 86_400)),
            id: "c1".into(),
            name: "db".into(),
            project: Some("shop".into()),
        }],
        images: vec![fixtures::Image {
            id: "sha256:0123456789abcdef".into(),
            size: Some(2048),
        }],
        volumes: vec![fixtures::Volume {
            name: "pgdata".into(),
            size: None,
        }],
        ..DockerItems::default()
    };
    let groups = rows::groups(&report(local_docker(items)), &[]);
    let group = only(&groups, rows::Kind::Docker);
    assert_eq!(group.lines.len(), 4);
    assert!(group.lines.iter().all(|line| line.reason.is_some()));
    assert!(group.lines.iter().any(|line| line.label == "db (shop)"));
    // The volume's size is unknown, so the total is a lower bound.
    assert_eq!(group.total.unwrap().text(), "\u{2265} 3.0 KiB");
}

#[test]
fn the_scan_line_names_the_phase_and_counts_the_item() {
    let (label, bar) = rows::scanning(None);
    assert_eq!(label, "Scanning...");
    assert_eq!(bar, Progress::Busy);

    let step = |phase, done, total| Step { done, phase, total };
    let (label, first) = rows::scanning(Some(step(Phase::Worktrees, 1, 4)));
    assert_eq!(label, "Scanning\u{2026} worktrees (2/4)");
    let (_, later) = rows::scanning(Some(step(Phase::Caches, 0, 3)));
    let (label, last) = rows::scanning(Some(step(Phase::Docker, 0, 1)));
    assert_eq!(label, "Scanning\u{2026} Docker (1/1)");
    let fraction = |bar| match bar {
        Progress::Working(fraction) => fraction,
        other => panic!("not a working bar: {other:?}"),
    };
    assert!(fraction(first) < fraction(later) && fraction(later) < fraction(last));
    assert!(fraction(last) < 1.);
}

#[test]
fn an_unchecked_worktree_makes_the_group_total_a_lower_bound() {
    let mut scanned = report(Docker::Unavailable(Unavailable::NotInstalled));
    let trees = &mut scanned.worktrees.workspaces;
    trees.push(removable("done", "/w/done"));
    let groups = rows::groups(&scanned, &[]);
    assert_eq!(
        only(&groups, rows::Kind::Worktrees).total.unwrap().text(),
        "1.0 MiB"
    );

    scanned
        .worktrees
        .workspaces
        .push(worktree("new", "/w/new", WorktreeState::NoPrData));
    let groups = rows::groups(&scanned, &[]);
    assert_eq!(
        only(&groups, rows::Kind::Worktrees).total.unwrap().text(),
        "\u{2265} 1.0 MiB"
    );
}
