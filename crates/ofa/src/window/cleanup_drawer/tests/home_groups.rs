use super::*;
use crate::cleanup::{HomeEntry, HomeScope, ItemKind, fixtures::FileId};
use rows::Kind;

const HOME: [Kind; 4] = [Kind::DevCaches, Kind::AppCaches, Kind::TempFiles, Kind::Ide];

fn entry(kind: ItemKind, scope: HomeScope, name: &str, ticked: bool) -> HomeEntry {
    let id = FileId { dev: 1, ino: 2 };
    HomeEntry {
        id,
        kind,
        name: name.into(),
        path: PathBuf::from("/home/u/.cache").join(name),
        root: PathBuf::from("/home/u/.cache"),
        root_id: id,
        scope,
        size: CacheSize::Exact(2 << 20),
        ticked,
    }
}

fn whole(kind: ItemKind, name: &str, ticked: bool) -> HomeEntry {
    entry(kind, HomeScope::Whole, name, ticked)
}

/// One entry in each home group, plus an unknown cache folder.
fn home_report() -> Report {
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report.home.found = vec![
        whole(ItemKind::DevCache, "npm", true),
        whole(ItemKind::DevCache, "maven", false),
        whole(ItemKind::AppCache, "thumbnails", true),
        whole(ItemKind::AppCache, "mystery", false),
        entry(ItemKind::Trash, HomeScope::Trash, "", false),
        entry(ItemKind::TempEntry, HomeScope::Temp, "/tmp/old", false),
        entry(ItemKind::IdeCache, HomeScope::OldFiles, "Claude", true),
    ];
    report
}

fn listing(report: &Report) -> Listing {
    Listing::new(report, &[])
}

fn labels(group: &rows::Group) -> Vec<&str> {
    group.lines.iter().map(|line| line.label.as_str()).collect()
}

#[test]
fn the_home_groups_follow_docker_in_display_order() {
    let report = home_report();
    let groups = rows::groups(&report, &[]);
    let kinds: Vec<Kind> = groups.iter().map(|group| group.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Worktrees,
            Kind::Caches,
            Kind::Docker,
            Kind::DevCaches,
            Kind::AppCaches,
            Kind::TempFiles,
            Kind::Logs,
            Kind::Ide,
            Kind::System,
        ]
    );
    assert_eq!(kinds, Kind::ALL);
    assert_eq!(labels(only(&groups, Kind::DevCaches)), ["npm", "maven"]);
    assert_eq!(
        labels(only(&groups, Kind::TempFiles)),
        ["Trash", "/tmp/old"]
    );
    assert_eq!(labels(only(&groups, Kind::Ide)), ["Claude"]);
    for group in groups.iter().filter(|group| HOME.contains(&group.kind)) {
        assert!(group.lines.iter().all(|line| line.item.is_some()));
        assert!(group.lines.iter().all(|line| !line.lock));
    }
}

#[test]
fn only_what_the_scan_ticked_starts_ticked() {
    let listing = listing(&home_report());
    let ticked: Vec<String> = listing
        .chosen()
        .iter()
        .map(|item| rows::label(item.target()))
        .collect();
    assert_eq!(ticked, ["npm", "thumbnails", "Claude"]);
}

#[test]
fn ticking_a_group_never_ticks_unknown_folders_trash_or_temp_entries() {
    let mut listing = listing(&home_report());
    for kind in HOME {
        listing.toggle_group(kind);
        listing.toggle_group(kind);
    }
    let chosen: Vec<String> = listing
        .chosen()
        .iter()
        .map(|item| rows::label(item.target()))
        .collect();
    // The group's own check is on, yet "mystery" and "maven" stay as they were.
    assert!(listing.group_ticked(Kind::AppCaches));
    assert!(chosen.contains(&"thumbnails".to_owned()));
    for left_alone in ["mystery", "maven", "Trash", "/tmp/old"] {
        assert!(!chosen.contains(&left_alone.to_owned()), "{left_alone}");
    }
    // Trash and temp entries have nothing a group tick could tick.
    assert!(!listing.has_items(Kind::TempFiles));
    listing.toggle_group(Kind::TempFiles);
    assert!(!listing.group_ticked(Kind::TempFiles));
}

#[test]
fn an_item_ticked_by_hand_counts_in_the_confirmation_and_a_group_clear_removes_it() {
    let mut listing = listing(&home_report());
    let mystery = item_of(&listing, "mystery");
    listing.toggle(mystery);
    assert!(listing.is_ticked(mystery));
    assert!(listing.chosen_counts().contains(&(Kind::AppCaches, 2)));
    // Ticking is bulk-only; unticking clears every member of the group.
    listing.toggle_group(Kind::AppCaches);
    assert!(!listing.is_ticked(mystery));
    assert!(!listing.is_ticked(item_of(&listing, "thumbnails")));
}

#[test]
fn a_home_size_is_an_upper_bound() {
    let groups = rows::groups(&home_report(), &[]);
    let dev = only(&groups, Kind::DevCaches);
    assert_eq!(dev.lines[0].size.as_deref(), Some("up to 2.0 MiB"));
    assert_eq!(dev.total.unwrap().text(), "up to 4.0 MiB");
    let mut report = home_report();
    report.home.found[0].size = CacheSize::AtLeast(1 << 20);
    let groups = rows::groups(&report, &[]);
    let dev = only(&groups, Kind::DevCaches);
    assert_eq!(dev.lines[0].size.as_deref(), Some("\u{2265} 1.0 MiB"));
    // A lower bound beside an upper one: off either way.
    assert!(dev.total.unwrap().text().starts_with('\u{2248}'));
}

#[test]
fn a_group_with_nothing_found_has_no_total() {
    let groups = rows::groups(&report(Docker::Unavailable(Unavailable::NotInstalled)), &[]);
    for kind in HOME {
        let group = only(&groups, kind);
        assert!(group.lines.is_empty());
        assert!(group.total.is_none());
    }
}

#[test]
fn an_unread_entry_is_noted_in_its_own_group_and_only_that_total_is_a_lower_bound() {
    let mut report = home_report();
    report.home.incomplete = vec![PathBuf::from("/home/u/.cache/mystery")];
    let groups = rows::groups(&report, &[]);
    let app = only(&groups, Kind::AppCaches);
    assert_eq!(app.notes.len(), 1);
    assert!(app.notes[0].contains("mystery"));
    // Unread and hard-linked: off either way.
    assert!(app.total.unwrap().text().starts_with('\u{2248}'));
    for kind in [Kind::DevCaches, Kind::TempFiles, Kind::Ide] {
        let group = only(&groups, kind);
        assert!(group.notes.is_empty());
        assert!(group.total.unwrap().text().starts_with("up to"));
    }
}

#[test]
fn a_root_level_note_sits_over_the_first_group_with_lines_and_leaves_totals_alone() {
    let mut report = report(Docker::Unavailable(Unavailable::NotInstalled));
    report.home.found = vec![whole(ItemKind::IdeCache, "Claude", true)];
    report.home.incomplete = vec![PathBuf::from("/home/u/gone")];
    let groups = rows::groups(&report, &[]);
    assert!(only(&groups, Kind::DevCaches).notes.is_empty());
    let ide = only(&groups, Kind::Ide);
    assert!(ide.notes[0].contains("/home/u/gone"));
    assert!(!ide.total.unwrap().text().starts_with('\u{2265}'));
}

#[test]
fn an_entry_of_no_home_group_is_still_drawn_with_its_checkbox() {
    let mut report = home_report();
    // Out of scan order too: its kind is no home group's.
    report
        .home
        .found
        .insert(2, whole(ItemKind::Journal, "odd", true));
    let groups = rows::groups(&report, &[]);
    let line = only(&groups, Kind::DevCaches)
        .lines
        .iter()
        .find(|line| line.label == "odd")
        .unwrap();
    assert!(line.item.is_some());
    // Every other line still has the item of its own entry.
    let items = report.items();
    for line in groups.iter().flat_map(|group| &group.lines) {
        let item = line.item.unwrap();
        assert_eq!(rows::label(items[item].target()), line.label);
    }
}

#[test]
fn the_unsupported_reason_does_not_name_build_caches() {
    let text = reasons::text(&cleanup::Reason::Unsupported);
    assert!(!text.contains("build caches"), "{text}");
}
