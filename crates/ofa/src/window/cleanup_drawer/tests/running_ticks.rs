use super::*;
use crate::cleanup::{
    ItemKind, PhoneRefusal, RunningPolicy, RunningUnit, Target, Why, ai_pick,
    fixtures::{Inspected, Labels, Unit},
};
use phone::lines;

pub(super) fn unit(name: &str, folder: &str, why: Vec<Why>) -> RunningUnit {
    let container = |n: u8, member: &str| Inspected {
        auto_remove: false,
        id: format!("{n:02x}").repeat(32),
        labels: Labels {
            project: Some(name.into()),
            working_dir: Some(folder.into()),
            ..Labels::default()
        },
        name: member.into(),
        network_mode: "bridge".into(),
        open_stdin: false,
        pid: 42,
        restart_policy: "no".into(),
        started_at: "2026-12-01T00:00:00Z".parse().unwrap(),
    };
    RunningUnit {
        folder: Some(PathBuf::from(folder)),
        policy: RunningPolicy::default(),
        samples: Vec::new(),
        unit: Unit {
            containers: vec![container(1, "app"), container(2, "db")],
            project: Some(name.into()),
            working_dir: Some(folder.into()),
        },
        uptime: Some(Duration::from_secs(3 * 86_400)),
        why,
    }
}

const GONE: Why = Why::Orphaned {
    in_work_tree: false,
};

/// An orphan, one gone from a Git checkout, and one only idle, with an
/// image beside them.
fn running_report() -> Report {
    report(local_docker(DockerItems {
        images: vec![fixtures::Image {
            id: "sha256:aaaaaaaaaaaa".into(),
            size: Some(1 << 20),
        }],
        offered: vec![
            unit(
                "gone",
                "/home/u/gone",
                vec![GONE, Why::Idle, Why::LongRunning],
            ),
            unit(
                "branch",
                "/home/u/repo/stack",
                vec![Why::Orphaned { in_work_tree: true }],
            ),
            unit("quiet", "/home/u/quiet", vec![Why::Idle]),
        ],
        ..DockerItems::default()
    }))
}

/// The index of the running unit `name` among the report's items, which
/// the listing's indices follow.
fn index_of(listing: &Listing, name: &str) -> usize {
    (0..64)
        .find(|index| {
            listing.item(*index).is_some_and(
                |item| matches!(item.target(), Target::Running { unit, .. } if unit.name() == name),
            )
        })
        .unwrap()
}

#[test]
fn only_an_orphan_outside_a_checkout_starts_ticked() {
    let listing = Listing::new(&running_report(), &[]);
    assert!(listing.is_ticked(index_of(&listing, "gone")));
    assert!(!listing.is_ticked(index_of(&listing, "branch")));
    assert!(!listing.is_ticked(index_of(&listing, "quiet")));
    let docker = only(&listing.groups, rows::Kind::Docker);
    // Running units come first, before the image.
    assert_eq!(docker.lines[0].label, "gone (2 containers)");
    let first: Vec<bool> = docker
        .lines
        .iter()
        .map(|line| {
            line.reason
                .as_deref()
                .is_some_and(|r| r.starts_with("Running; "))
        })
        .collect();
    assert_eq!(first, [true, true, true, false]);
    let reason = docker.lines[0].reason.as_deref().unwrap();
    assert!(
        reason.starts_with("Running; Its project folder is gone"),
        "{reason}"
    );
}

#[test]
fn an_orphan_still_in_use_starts_unticked() {
    let busy = report(local_docker(DockerItems {
        offered: vec![unit("moved", "/home/u/moved", vec![GONE, Why::LongRunning])],
        ..DockerItems::default()
    }));
    let listing = Listing::new(&busy, &[]);
    assert!(!listing.is_ticked(index_of(&listing, "moved")));
}

#[test]
fn an_orphan_with_a_pane_in_its_folder_starts_unticked() {
    let open = [PathBuf::from("/home/u/gone/web")];
    let listing = Listing::new(&running_report(), &open);
    assert!(!listing.is_ticked(index_of(&listing, "gone")));
}

#[test]
fn the_group_checkbox_never_ticks_a_running_unit() {
    let mut listing = Listing::new(&running_report(), &[]);
    listing.clear_ticks();
    listing.toggle_group(rows::Kind::Docker);
    for name in ["gone", "branch", "quiet"] {
        assert!(!listing.is_ticked(index_of(&listing, name)), "{name}");
    }
}

#[test]
fn ai_and_the_phone_never_pick_a_running_unit() {
    let report = running_report();
    let listing = Listing::new(&report, &[]);
    for item in report.items() {
        if matches!(item.target(), Target::Running { .. }) {
            assert!(!ai_pick::is_safe_auto(item.target(), false));
        }
    }
    let (shown, _) = lines::offered(&listing);
    let running: Vec<_> = shown
        .iter()
        .filter(|line| line.kind == ItemKind::RunningContainer)
        .collect();
    assert_eq!(running.len(), 3);
    assert!(running.iter().all(|line| !line.phone && !line.ticked));
    let gone = index_of(&listing, "gone");
    assert!(matches!(
        lines::picked(&listing, &[gone]),
        Err(PhoneRefusal::ComputerOnly(_))
    ));
    // A phone run names only its own ids: the ticked orphan stays out.
    let image = shown
        .iter()
        .find(|line| line.kind == ItemKind::Image)
        .unwrap()
        .id;
    let picked = lines::picked(&listing, &[image]).unwrap();
    assert!(
        picked
            .iter()
            .all(|item| !matches!(item.target(), Target::Running { .. }))
    );
}

#[test]
fn the_confirmation_names_each_ticked_unit_and_its_missing_folder() {
    let mut listing = Listing::new(&running_report(), &[]);
    assert_eq!(
        listing.running_chosen(),
        [("gone".to_owned(), 2, Some("/home/u/gone".to_owned()))]
    );
    listing.clear_ticks();
    assert!(listing.running_chosen().is_empty());
}
