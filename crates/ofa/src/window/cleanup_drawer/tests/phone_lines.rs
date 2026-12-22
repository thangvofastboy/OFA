use super::*;
use crate::cleanup::{
    FreedGroup, ItemKind, MAX_ENTRY_LINES, MAX_LINES, MAX_PHONE_IDS, PhoneRefusal, SystemEntry,
    SystemPart,
};
use phone::{Audit, lines};

fn listing_of(scanned: &Scanned) -> Listing {
    Listing::new(&scanned.report, &scanned.open)
}

#[test]
fn volumes_containers_and_system_lines_are_for_the_computer_only() {
    let mut scanned = offered();
    scanned.report.system.found = vec![SystemEntry::AptCache(CacheSize::Exact(5 << 20))];
    let listing = listing_of(&scanned);
    let (lines, _) = lines::offered(&listing);
    let phone = |label: &str| {
        lines
            .iter()
            .find(|line| line.name == label)
            .map(|line| line.phone)
    };
    assert_eq!(phone("Volume pgdata"), Some(false));
    assert_eq!(phone("db"), Some(false));
    assert_eq!(phone("/w/lib/target"), Some(true));
    assert_eq!(phone("Build cache"), Some(true));
    let system = lines
        .iter()
        .find(|line| line.group == FreedGroup::System(SystemPart::AptCache))
        .unwrap();
    assert!(!system.phone && !system.ticked);
    // Nothing the phone may not remove starts ticked, and every line is
    // the item its id names.
    for line in &lines {
        assert!(line.phone || !line.ticked, "{line:?}");
        let item = listing.item(line.id).unwrap();
        assert_eq!(ItemKind::of(item.target()), line.kind);
    }
    assert!(matches!(
        lines::picked(&listing, &[item_of(&listing, "/w/lib/target"), system.id]),
        Err(PhoneRefusal::ComputerOnly(_))
    ));
}

#[test]
fn a_pick_is_refused_whole_for_any_id_the_phone_may_not_remove() {
    let listing = listing_of(&offered());
    let cache = item_of(&listing, "/w/lib/target");
    let refused = |ids: Vec<usize>| lines::picked(&listing, &ids).unwrap_err();
    assert!(matches!(refused(Vec::new()), PhoneRefusal::Empty));
    assert!(matches!(
        refused(vec![cache; MAX_PHONE_IDS + 1]),
        PhoneRefusal::TooMany(_)
    ));
    assert!(matches!(
        refused(vec![cache, 999]),
        PhoneRefusal::Unknown(999)
    ));
    assert!(matches!(
        refused(vec![cache, item_of(&listing, "Volume pgdata")]),
        PhoneRefusal::ComputerOnly(_)
    ));
    assert!(matches!(
        refused(vec![cache, item_of(&listing, "db")]),
        PhoneRefusal::ComputerOnly(_)
    ));
    // A repeated id is one item, in the scan's order.
    let build = item_of(&listing, "Build cache");
    let items = lines::picked(&listing, &[build, cache, cache]).unwrap();
    let labels: Vec<String> = items
        .iter()
        .map(|item| rows::label(item.target()))
        .collect();
    assert_eq!(labels, ["/w/lib/target", "Build cache"]);
}

#[test]
fn a_worktree_a_pane_is_open_in_stays_on_the_computer() {
    let mut scanned = offered();
    scanned.open.push(PathBuf::from("/w/done/src"));
    let listing = listing_of(&scanned);
    let (lines, _) = lines::offered(&listing);
    let tree = lines
        .iter()
        .find(|line| line.kind == ItemKind::Workspace)
        .unwrap();
    assert!(!tree.phone && !tree.ticked);
    assert!(matches!(
        lines::picked(&listing, &[tree.id]),
        Err(PhoneRefusal::Workspace(_))
    ));
}

#[test]
fn lines_past_the_cap_are_counted_and_cannot_be_picked() {
    let mut scanned = offered();
    scanned.report.caches.found = (0..MAX_LINES + 10)
        .map(|n| cache(&format!("/w/{n}"), "target", CacheSize::Exact(1)))
        .collect();
    let listing = listing_of(&scanned);
    let (lines, more) = lines::offered(&listing);
    let caches = lines
        .iter()
        .filter(|line| line.group == FreedGroup::Caches)
        .count();
    assert_eq!(caches, MAX_LINES);
    assert_eq!(more.get(&FreedGroup::Caches), Some(&10));
    let hidden = listing
        .groups
        .iter()
        .flat_map(|group| &group.lines)
        .filter_map(|line| line.item)
        .find(|id| !lines.iter().any(|line| line.id == *id))
        .unwrap();
    assert!(matches!(
        lines::picked(&listing, &[hidden]),
        Err(PhoneRefusal::Unknown(_))
    ));
}

#[test]
fn the_cap_hides_the_smallest_lines() {
    let mut scanned = offered();
    // Smallest first, so the drawer's order alone would keep the smallest.
    scanned.report.caches.found = (1..=MAX_LINES as u64 + 10)
        .map(|n| cache(&format!("/w/{n}"), "target", CacheSize::Exact(n)))
        .collect();
    let (lines, _) = lines::offered(&listing_of(&scanned));
    let sizes: Vec<u64> = lines
        .iter()
        .filter(|line| line.group == FreedGroup::Caches)
        .map(|line| line.size.bytes)
        .collect();
    assert_eq!(sizes.len(), MAX_LINES);
    assert!(sizes.iter().all(|bytes| *bytes > 10), "{sizes:?}");
}

#[test]
fn each_report_group_has_its_own_cap() {
    let mut scanned = offered();
    // One drawer group, two report groups: the journal is the smallest
    // line but is not pushed out by the snap revisions.
    scanned.report.system.found = (0..MAX_ENTRY_LINES + 1)
        .map(|n| {
            SystemEntry::Snap(fixtures::Snap {
                name: format!("snap{n}"),
                revision: "1".into(),
                size: Some(1 << 20),
            })
        })
        .chain([SystemEntry::Journal(1)])
        .collect();
    let (lines, more) = lines::offered(&listing_of(&scanned));
    let count = |group| lines.iter().filter(|line| line.group == group).count();
    let snaps = FreedGroup::System(SystemPart::Snaps);
    assert_eq!(count(snaps), MAX_ENTRY_LINES);
    assert_eq!(count(FreedGroup::System(SystemPart::Journal)), 1);
    assert_eq!(more.get(&snaps), Some(&1));
}

#[test]
fn the_audit_names_items_by_label_and_is_bounded() {
    let mut scanned = offered();
    scanned.report.caches.found = (0..400)
        .map(|n| cache(&format!("/w/{n}"), "target", CacheSize::Exact(1)))
        .collect();
    let items = scanned.report.items();
    let audit = Audit::new("Pixel".into(), &items);
    assert_eq!(audit.labels.len(), 300);
    assert_eq!(audit.labels[0], "/w/0/target");
    assert!(audit.line().starts_with("Started from Pixel at "));
}

#[test]
fn groups_go_over_the_wire_as_one_flat_name() {
    let names = serde_json::to_value([
        FreedGroup::Caches,
        FreedGroup::IdeCaches,
        FreedGroup::System(SystemPart::Journal),
    ])
    .unwrap();
    assert_eq!(
        names,
        serde_json::json!(["caches", "ide_caches", "journal"])
    );
    let back: Vec<FreedGroup> = serde_json::from_value(names).unwrap();
    assert_eq!(back[2], FreedGroup::System(SystemPart::Journal));
}
