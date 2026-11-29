use super::*;
use crate::cleanup::{
    Item, SystemEntry, SystemNote, SystemPart,
    fixtures::{Package, Snap},
};
use rows::Kind;

fn system_report() -> Report {
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report.system.found = vec![
        SystemEntry::AptCache(CacheSize::Exact(5 << 20)),
        SystemEntry::Package(Package {
            kernel: true,
            name: "linux-image-6.1.0-1-amd64".into(),
        }),
        SystemEntry::Package(Package {
            kernel: false,
            name: "libfoo".into(),
        }),
        SystemEntry::Snap(Snap {
            name: "core".into(),
            revision: "100".into(),
            size: Some(3 << 20),
        }),
        SystemEntry::Journal(7 << 20),
    ];
    report
}

fn group_of(report: &Report, notes: &[SystemNote]) -> rows::Group {
    let items: Vec<Item> = report.items();
    home_rows::system(report, &items, notes)
}

#[test]
fn every_system_row_has_a_lock_and_nothing_is_ticked() {
    let report = system_report();
    let group = group_of(&report, &[]);
    assert_eq!(group.kind, Kind::System);
    assert_eq!(group.lines.len(), 5);
    assert!(
        group
            .lines
            .iter()
            .all(|line| line.lock && line.item.is_some())
    );
    assert!(group.notes[0].contains("administrator password"));
    let listing = Listing::new(&report, &[]);
    assert!(!listing.any_chosen());
}

#[test]
fn ticking_the_system_group_ticks_nothing_but_a_row_ticks_by_hand() {
    let report = system_report();
    let mut listing = Listing::new(&report, &[]);
    assert!(!listing.has_items(Kind::System));
    listing.toggle_group(Kind::System);
    assert!(!listing.any_chosen());
    let snap = item_of(&listing, "core revision 100");
    listing.toggle(snap);
    assert_eq!(listing.chosen_counts(), [(Kind::System, 1)]);
}

#[test]
fn sizes_say_what_is_known() {
    let group = group_of(&system_report(), &[]);
    let sizes: Vec<Option<&str>> = group
        .lines
        .iter()
        .map(|line| line.size.as_deref())
        .collect();
    assert_eq!(
        sizes,
        [
            Some("5.0 MiB"),
            None,
            None,
            Some("3.0 MiB"),
            Some("up to 7.0 MiB"),
        ]
    );
    // A package has no size and the journal's is an upper bound, so the
    // total may be off either way.
    assert!(group.total.unwrap().text().starts_with('\u{2248}'));
    assert_eq!(group.lines[1].reason.as_deref(), Some("Old kernel"));
}

#[test]
fn what_the_caps_left_out_is_counted_not_listed() {
    let mut report = system_report();
    report.system.more_packages = 3;
    report.system.more_snaps = 2;
    let group = group_of(&report, &[]);
    assert_eq!(group.more, 5);
    assert_eq!(group.lines.len(), 5);
}

#[test]
fn unavailable_and_failed_groups_are_notes_with_their_reasons() {
    let notes = [
        SystemNote::MissingProgram {
            part: SystemPart::Snaps,
            program: "/usr/bin/snap".into(),
        },
        SystemNote::NotLinux {
            part: SystemPart::Journal,
        },
        SystemNote::Failed {
            detail: "apt-get could not simulate".into(),
            part: SystemPart::Packages,
        },
    ];
    let report = report(Docker::Unavailable(Unavailable::NotInstalled));
    let group = group_of(&report, &notes);
    assert!(group.lines.is_empty() && group.total.is_none());
    assert_eq!(group.notes.len(), 3);
    assert!(group.notes[0].contains("/usr/bin/snap"));
    assert!(group.notes[1].contains("Linux"));
    assert!(group.notes[2].contains("apt-get could not simulate"));
}

#[test]
fn the_overviews_notes_reach_the_listing() {
    let listing = Listing::new(&report(Docker::Unavailable(Unavailable::NotInstalled)), &[]);
    let system = only(&listing.groups, Kind::System);
    // Nothing is previewed in a report built by hand, so nothing is noted.
    assert_eq!(system.notes.len(), listing.overview().system_notes.len());
}

#[test]
fn a_system_that_is_not_linux_says_so_once() {
    let notes: Vec<SystemNote> = SystemPart::ALL
        .iter()
        .map(|part| SystemNote::NotLinux { part: *part })
        .collect();
    let report = report(Docker::Unavailable(Unavailable::NotInstalled));
    let group = group_of(&report, &notes);
    assert_eq!(group.notes, ["Only available on Linux"]);
}
