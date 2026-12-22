use super::{
    remove_flow::{start, state},
    *,
};
use crate::window::cleanup_drawer::{
    removal::Summary,
    report::{RunReport, freed_text, group_bars, space},
};
use crate::{
    cleanup::{
        Freed, FreedByGroup, FreedGroup as Group, MountChange, Outcome, RunSpace,
        SystemPart as Part,
    },
    disks::Mount,
};
use std::path::PathBuf;

fn freed(bytes: u64, at_least: bool, up_to: bool) -> Freed {
    Freed {
        at_least,
        bytes,
        up_to,
    }
}

#[test]
fn each_group_gets_its_share_of_what_was_freed() {
    let input = [
        (Group::Caches, freed(3 << 20, false, false)),
        (Group::Docker, freed(1 << 20, true, false)),
    ];
    let bars = group_bars(input);
    assert_eq!(
        bars.iter().map(|bar| bar.group).collect::<Vec<_>>(),
        input.iter().map(|(group, _)| *group).collect::<Vec<_>>()
    );
    assert!((bars[0].share - 0.75).abs() < 1e-6);
    assert!((bars[1].share - 0.25).abs() < 1e-6);
    assert_eq!(bars[0].text, "3.0 MiB");
    assert_eq!(bars[1].text, "\u{2265} 1.0 MiB");
}

#[test]
fn a_group_with_no_bytes_it_could_count_gets_no_bar() {
    // Containers only: nothing measurable, so no "≥ 0 B" row.
    let bars = group_bars([
        (Group::Docker, freed(0, true, false)),
        (Group::System(Part::Packages), freed(0, true, false)),
    ]);
    assert!(bars.is_empty());
    let bars = group_bars([
        (Group::Docker, freed(0, true, false)),
        (Group::Caches, freed(5, false, false)),
    ]);
    assert_eq!(bars.len(), 1);
    assert!((bars[0].share - 1.).abs() < 1e-6);
}

#[test]
fn a_size_says_which_way_it_may_be_off() {
    assert_eq!(freed_text(freed(2 << 20, false, false)), "2.0 MiB");
    assert_eq!(freed_text(freed(2 << 20, false, true)), "up to 2.0 MiB");
    assert_eq!(freed_text(freed(2 << 20, true, false)), "\u{2265} 2.0 MiB");
    assert_eq!(freed_text(freed(2 << 20, true, true)), "\u{2248} 2.0 MiB");
}

fn change(point: &str, file_system: &str, before: u64, after: u64) -> MountChange {
    MountChange {
        after,
        before,
        mount: Mount {
            available: after,
            file_system: file_system.into(),
            mount_point: PathBuf::from(point),
            name: point.into(),
            total: 10 << 30,
        },
    }
}

#[test]
fn each_disk_shows_its_space_before_and_after() {
    let shown = space(&[
        change("/", "ext4", 1 << 30, 3 << 30),
        change("/tmp", "tmpfs", 2 << 20, 1 << 20),
    ]);
    assert_eq!(shown.mounts.len(), 2);
    let root = &shown.mounts[0];
    assert_eq!(
        (
            root.label.as_str(),
            root.before.as_str(),
            root.after.as_str()
        ),
        ("/", "1.0 GiB", "3.0 GiB")
    );
    assert_eq!(root.gained, "+2.0 GiB");
    assert!(!root.memory);
    let tmp = &shown.mounts[1];
    assert!(tmp.memory);
    assert_eq!(tmp.label, "Memory (/tmp)");
    // Something else wrote more than was freed.
    assert_eq!(tmp.gained, "\u{2212}1.0 MiB");
    assert!(!shown.snapshots);
}

#[test]
fn btrfs_or_zfs_brings_the_snapshot_note() {
    assert!(space(&[change("/", "btrfs", 1, 2)]).snapshots);
    assert!(space(&[change("/home", "zfs", 1, 2)]).snapshots);
}

#[test]
fn each_report_is_told_apart_so_its_bars_grow_in_once() {
    let none = FreedByGroup::default();
    assert_ne!(RunReport::new(&none).serial, RunReport::new(&none).serial);
    assert!(RunReport::new(&none).groups.is_empty());
}

#[gpui::test]
fn a_finished_run_shows_its_groups_and_then_its_space(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let items = offered().report.items();
    let mut by_group = FreedByGroup::default();
    for item in &items {
        by_group.add(item.target(), freed(1 << 20, false, false));
    }
    let expected: Vec<Group> = by_group.iter().map(|(group, _)| group).collect();
    start(
        &view,
        &REMOVAL,
        move |_, _| Outcome {
            by_group,
            done: items,
            ..Outcome::default()
        },
        cx,
    );
    tick_until(cx, |cx| state(&view, cx, |drawer| drawer.summary.is_some()));
    draw(cx);
    let groups = state(&view, cx, |drawer| {
        let report = &drawer.summary.as_ref().unwrap().report;
        report
            .groups
            .iter()
            .map(|bar| bar.group)
            .collect::<Vec<_>>()
    });
    assert_eq!(groups, expected);
    for selector in ["cleanup-summary", "cleanup-share", "cleanup-group-freed"] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }

    // Both reads in: the space is copied once, then drawn from the copy.
    view.update(cx, |view, cx| {
        let drawer = view.cleanup_drawer.as_mut().unwrap();
        drawer.summary.as_mut().unwrap().report.space = None;
        let run = RunSpace::default();
        run.before.set(vec![change("/", "btrfs", 1, 1).mount]);
        run.after.set(vec![change("/", "btrfs", 5, 5).mount]);
        drawer.run_space = run;
        view.settle_cleanup_space();
        cx.notify();
    });
    draw(cx);
    let space = state(&view, cx, |drawer| {
        drawer.summary.as_ref().unwrap().report.space.clone()
    })
    .unwrap();
    assert_eq!(space.mounts.len(), 1);
    assert_eq!(space.mounts[0].gained, "+4 B");
    for selector in ["cleanup-space", "cleanup-snapshot-note"] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
}

#[test]
fn every_row_s_item_lands_in_a_bar_of_its_swatch() {
    use crate::cleanup::{
        HomeEntry, HomeScope, ItemKind, SystemEntry,
        fixtures::{FileId, Package, Snap},
    };
    use crate::window::cleanup_drawer::palette::groups_of;
    let mut report = offered().report;
    let id = FileId { dev: 1, ino: 2 };
    let home = |kind, scope, name: &str| HomeEntry {
        id,
        kind,
        name: name.into(),
        path: PathBuf::from("/home/u/.cache").join(name),
        root: PathBuf::from("/home/u/.cache"),
        root_id: id,
        scope,
        size: CacheSize::Exact(1 << 20),
        ticked: false,
    };
    report.home.found = vec![
        home(ItemKind::DevCache, HomeScope::Whole, "npm"),
        home(ItemKind::AppCache, HomeScope::Whole, "thumbnails"),
        home(ItemKind::Trash, HomeScope::Trash, ""),
        home(ItemKind::TempEntry, HomeScope::Temp, "/tmp/old"),
        home(ItemKind::IdeCache, HomeScope::OldFiles, "Claude"),
        home(
            ItemKind::UserLog,
            HomeScope::OldFiles,
            "state logs (goose/logs)",
        ),
    ];
    report.system.found = vec![
        SystemEntry::AptCache(CacheSize::Exact(1)),
        SystemEntry::Package(Package {
            kernel: false,
            name: "libfoo".into(),
        }),
        SystemEntry::Snap(Snap {
            name: "core".into(),
            revision: "1".into(),
            size: Some(1),
        }),
        SystemEntry::Journal(1),
    ];
    report
        .system
        .found
        .extend(Part::ALL.iter().filter_map(|part| {
            matches!(
                part,
                Part::RotatedLogs | Part::CrashReports | Part::Coredumps | Part::SnapdCache
            )
            .then_some(SystemEntry::Sweep {
                files: 1,
                part: *part,
                size: Some(CacheSize::Exact(1)),
            })
        }));
    let items = report.items();
    let listing = Listing::new(&report, &[]);
    let mut seen = Vec::new();
    for group in &listing.groups {
        for item in group.lines.iter().filter_map(|line| line.item) {
            let bar = Group::of(items[item].target());
            assert!(
                groups_of(group.kind).any(|owner| owner == bar),
                "{:?} row feeds the {bar:?} bar",
                group.kind
            );
            seen.push(bar);
        }
    }
    for group in Group::all() {
        assert!(seen.contains(&group), "no row feeds {group:?}");
    }
}

#[test]
fn a_bar_eases_from_the_value_last_shown() {
    use crate::cleanup::RemoveProgress;
    use crate::window::drawer_kit::bars::Eased;
    use std::cell::Cell;
    let step = |done| RemoveProgress {
        command: None,
        done,
        item: offered().report.items()[0].clone(),
        total: 4,
    };
    assert_eq!(removal::removing(Some(&step(2))).1, 0.5);
    assert_eq!(removal::removing(None).1, 0.);
    let shown = Cell::new(Eased::default());
    assert_eq!(Eased::toward(&shown, 0.25), (0., 0.25));
    // Repainted at the same value: the same span, so it does not restart.
    assert_eq!(Eased::toward(&shown, 0.25), (0., 0.25));
    // Two steps landed between paints: it moves on from what was shown.
    assert_eq!(Eased::toward(&shown, 0.75), (0.25, 0.75));
}

#[gpui::test]
fn a_vacuum_reports_what_it_measured_not_what_the_scan_guessed(cx: &mut TestAppContext) {
    use crate::cleanup::{ItemKind, Size, SystemEntry};
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    // Scanned at 1.8 GiB; the vacuum measured 50 MiB gone.
    let mut scanned = offered().report;
    scanned.system.found = vec![SystemEntry::Journal(1843 << 20)];
    let journal = scanned
        .items()
        .into_iter()
        .find(|item| matches!(item.target(), cleanup::Target::System(_)))
        .unwrap();
    let measured = Freed::of(
        ItemKind::Journal,
        Some(Size {
            bytes: 50 << 20,
            exact: true,
        }),
    );
    let mut by_group = FreedByGroup::default();
    by_group.add(journal.target(), measured);
    start(
        &view,
        &REMOVAL,
        move |_, _| Outcome {
            by_group,
            done: vec![journal],
            freed: measured,
            ..Outcome::default()
        },
        cx,
    );
    tick_until(cx, |cx| state(&view, cx, |drawer| drawer.summary.is_some()));
    draw(cx);
    state(&view, cx, |drawer| {
        let summary = drawer.summary.as_ref().unwrap();
        assert_eq!(summary.freed_text(), "50.0 MiB");
        let bars = &summary.report.groups;
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].group, Group::System(Part::Journal));
        assert_eq!(bars[0].text, "50.0 MiB");
        assert!((bars[0].share - 1.).abs() < 1e-6);
    });
    assert!(cx.debug_bounds("cleanup-group-bar").is_some());
}

#[test]
fn what_stayed_is_put_together_once() {
    let summary = Summary::new(
        Freed::default(),
        RunReport::default(),
        vec![("a".into(), "why".into())],
        vec!["w".into()],
    );
    assert_eq!(
        summary.stayed,
        [
            ("a".to_owned(), "why".to_owned()),
            ("w".to_owned(), "Requested".to_owned())
        ]
    );
}

#[gpui::test]
fn the_live_line_shows_the_command_only_while_one_runs(cx: &mut TestAppContext) {
    use crate::cleanup::RemoveProgress;
    use std::sync::mpsc;
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let item = offered().report.items()[1].clone();
    let (next, wait) = mpsc::channel::<()>();
    let (seen, shown) = mpsc::channel::<()>();
    start(
        &view,
        &REMOVAL,
        move |_, job| {
            let step = |command: Option<&str>| RemoveProgress {
                command: command.map(str::to_owned),
                done: 0,
                item: item.clone(),
                total: 2,
            };
            *job.progress().lock().unwrap() = Some(step(None));
            let _ = seen.send(());
            let _ = wait.recv();
            *job.progress().lock().unwrap() = Some(step(Some("apt-get clean")));
            let _ = seen.send(());
            let _ = wait.recv();
            Outcome::default()
        },
        cx,
    );
    shown.recv().unwrap();
    draw(cx);
    assert!(cx.debug_bounds("cleanup-pulse").is_some());
    assert!(cx.debug_bounds("cleanup-command").is_none());
    next.send(()).unwrap();
    shown.recv().unwrap();
    draw(cx);
    assert!(cx.debug_bounds("cleanup-command").is_some());
    next.send(()).unwrap();
    tick_until(cx, |cx| state(&view, cx, |drawer| drawer.summary.is_some()));
}

#[gpui::test]
fn the_worktrees_bar_starts_from_empty_not_from_the_items_bar(cx: &mut TestAppContext) {
    use crate::window::drawer_kit::bars::Eased;
    use std::sync::mpsc;
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx) = drawer_window(cx);
    open_offered(&view, &SLOT, cx);
    let (finish, wait) = mpsc::channel::<()>();
    start(
        &view,
        &REMOVAL,
        move |_, _| {
            let _ = wait.recv();
            Outcome::default()
        },
        cx,
    );
    // The items' bar was last drawn near its end.
    view.update(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        Eased::toward(&drawer.progress_shown, 0.75);
    });
    finish.send(()).unwrap();
    tick_until(cx, |cx| state(&view, cx, |drawer| drawer.summary.is_some()));
    assert_eq!(
        state(&view, cx, |drawer| drawer.progress_shown.get()),
        Eased::default()
    );
}
