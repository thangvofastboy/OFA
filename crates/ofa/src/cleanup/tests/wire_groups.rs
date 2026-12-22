//! The names the cleanup report sends: groups, item kinds, cache kinds and
//! system parts. A system part is sent untagged, by its own name, so no
//! group of the report's own may share one.
use super::*;
use crate::cleanup::{CacheLine, FreedGroup as Group, ItemKind, Size, SystemPart};
use serde::{Serialize, de::DeserializeOwned};

/// Every cache kind, by the name it is sent as.
pub(super) const KINDS: &[Kind] = &[
    // keep-sorted start
    Kind::Cargo,
    Kind::Coverage,
    Kind::Dist,
    Kind::Gradle,
    Kind::GradleBuild,
    Kind::MypyCache,
    Kind::Next,
    Kind::Node,
    Kind::ParcelCache,
    Kind::PytestCache,
    Kind::Python,
    Kind::RuffCache,
    Kind::Tox,
    Kind::Turbo,
    Kind::Venv,
    // keep-sorted end
];

/// Every item kind.
const ITEM_KINDS: &[ItemKind] = &[
    // keep-sorted start
    ItemKind::AppCache,
    ItemKind::AptCache,
    ItemKind::AptPackage,
    ItemKind::BuildCache,
    ItemKind::Cache,
    ItemKind::Container,
    ItemKind::Coredump,
    ItemKind::CrashReport,
    ItemKind::DevCache,
    ItemKind::IdeCache,
    ItemKind::Image,
    ItemKind::Journal,
    ItemKind::Prune,
    ItemKind::RotatedLogs,
    ItemKind::RunningContainer,
    ItemKind::SnapdCache,
    ItemKind::SnapRevision,
    ItemKind::SnapUserData,
    ItemKind::TempEntry,
    ItemKind::Trash,
    ItemKind::UserLog,
    ItemKind::Volume,
    ItemKind::Workspace,
    // keep-sorted end
];

/// The variant after `kind` in the lists above. The match has no wildcard, so
/// a new variant fails to compile until it is linked in here, and
/// `the_kind_lists_hold_every_variant` then checks the lists against it.
fn next_kind(kind: Kind) -> Option<Kind> {
    match kind {
        Kind::Cargo => Some(Kind::Coverage),
        Kind::Coverage => Some(Kind::Dist),
        Kind::Dist => Some(Kind::Gradle),
        Kind::Gradle => Some(Kind::GradleBuild),
        Kind::GradleBuild => Some(Kind::MypyCache),
        Kind::MypyCache => Some(Kind::Next),
        Kind::Next => Some(Kind::Node),
        Kind::Node => Some(Kind::ParcelCache),
        Kind::ParcelCache => Some(Kind::PytestCache),
        Kind::PytestCache => Some(Kind::Python),
        Kind::Python => Some(Kind::RuffCache),
        Kind::RuffCache => Some(Kind::Tox),
        Kind::Tox => Some(Kind::Turbo),
        Kind::Turbo => Some(Kind::Venv),
        Kind::Venv => None,
    }
}

/// Like `next_kind`, for item kinds.
fn next_item_kind(kind: ItemKind) -> Option<ItemKind> {
    match kind {
        ItemKind::AppCache => Some(ItemKind::AptCache),
        ItemKind::AptCache => Some(ItemKind::AptPackage),
        ItemKind::AptPackage => Some(ItemKind::BuildCache),
        ItemKind::BuildCache => Some(ItemKind::Cache),
        ItemKind::Cache => Some(ItemKind::Container),
        ItemKind::Container => Some(ItemKind::Coredump),
        ItemKind::Coredump => Some(ItemKind::CrashReport),
        ItemKind::CrashReport => Some(ItemKind::DevCache),
        ItemKind::DevCache => Some(ItemKind::IdeCache),
        ItemKind::IdeCache => Some(ItemKind::Image),
        ItemKind::Image => Some(ItemKind::Journal),
        ItemKind::Journal => Some(ItemKind::Prune),
        ItemKind::Prune => Some(ItemKind::RotatedLogs),
        ItemKind::RotatedLogs => Some(ItemKind::RunningContainer),
        ItemKind::RunningContainer => Some(ItemKind::SnapdCache),
        ItemKind::SnapdCache => Some(ItemKind::SnapRevision),
        ItemKind::SnapRevision => Some(ItemKind::SnapUserData),
        ItemKind::SnapUserData => Some(ItemKind::TempEntry),
        ItemKind::TempEntry => Some(ItemKind::Trash),
        ItemKind::Trash => Some(ItemKind::UserLog),
        ItemKind::UserLog => Some(ItemKind::Volume),
        ItemKind::Volume => Some(ItemKind::Workspace),
        ItemKind::Workspace => None,
    }
}

#[test]
fn the_kind_lists_hold_every_variant() {
    let kinds: Vec<Kind> = std::iter::successors(Some(KINDS[0]), |kind| next_kind(*kind)).collect();
    assert_eq!(kinds, KINDS);
    let items: Vec<ItemKind> =
        std::iter::successors(Some(ITEM_KINDS[0]), |kind| next_item_kind(*kind)).collect();
    assert_eq!(items, ITEM_KINDS);
}

/// The name `value` is sent as.
fn name(value: &impl Serialize) -> String {
    match serde_json::to_value(value).unwrap() {
        serde_json::Value::String(name) => name,
        other => panic!("not a name: {other}"),
    }
}

/// `value` sent and read back is itself.
fn round_trips<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) {
    let back: T = serde_json::from_value(serde_json::to_value(value).unwrap()).unwrap();
    assert_eq!(&back, value);
}

#[test]
fn no_group_of_the_report_shares_a_name_with_a_system_part() {
    let parts: Vec<String> = SystemPart::ALL.iter().map(name).collect();
    for group in Group::all().filter(|group| !matches!(group, Group::System(_))) {
        let own = name(&group);
        assert!(!parts.contains(&own), "{group:?} is sent as the part {own}");
    }
}

#[test]
fn every_group_item_kind_cache_kind_and_part_reads_back_as_itself() {
    Group::all().for_each(|group| round_trips(&group));
    ITEM_KINDS.iter().for_each(round_trips);
    KINDS.iter().for_each(round_trips);
    SystemPart::ALL.iter().for_each(round_trips);
}

#[test]
fn the_wider_scan_sends_the_names_the_docs_and_the_phone_read() {
    assert_eq!(name(&Group::Logs), "logs");
    for (part, sent) in [
        (SystemPart::RotatedLogs, "rotated_logs"),
        (SystemPart::CrashReports, "crash_reports"),
        (SystemPart::Coredumps, "coredumps"),
        (SystemPart::SnapdCache, "snapd_cache"),
    ] {
        assert_eq!(name(&part), sent);
        assert_eq!(name(&Group::System(part)), sent);
    }
    for (kind, sent) in [
        (ItemKind::Coredump, "coredump"),
        (ItemKind::CrashReport, "crash_report"),
        (ItemKind::RotatedLogs, "rotated_logs"),
        (ItemKind::SnapUserData, "snap_user_data"),
        (ItemKind::SnapdCache, "snapd_cache"),
        (ItemKind::UserLog, "user_log"),
    ] {
        assert_eq!(name(&kind), sent);
    }
    for (kind, sent) in [
        (Kind::Coverage, "coverage"),
        (Kind::Dist, "dist"),
        (Kind::MypyCache, "mypy_cache"),
        (Kind::Next, "next"),
        (Kind::ParcelCache, "parcel_cache"),
        (Kind::PytestCache, "pytest_cache"),
        (Kind::RuffCache, "ruff_cache"),
        (Kind::Tox, "tox"),
        (Kind::Turbo, "turbo"),
        (Kind::Venv, "venv"),
    ] {
        assert_eq!(name(&kind), sent);
    }
}

#[test]
fn a_new_item_kind_lands_in_its_group() {
    assert_eq!(Group::from(ItemKind::UserLog), Group::Logs);
    assert_eq!(Group::from(ItemKind::SnapUserData), Group::AppCaches);
    for (kind, part) in [
        (ItemKind::RotatedLogs, SystemPart::RotatedLogs),
        (ItemKind::CrashReport, SystemPart::CrashReports),
        (ItemKind::Coredump, SystemPart::Coredumps),
        (ItemKind::SnapdCache, SystemPart::SnapdCache),
    ] {
        assert_eq!(Group::from(kind), Group::System(part));
    }
}

#[test]
fn outside_repo_is_sent_only_when_true_and_older_reports_read_as_false() {
    let line = |outside_repo| CacheLine {
        kind: Kind::Node,
        open: false,
        outside_repo,
        path: "/home/u/work/shop/node_modules".into(),
        size: Size {
            bytes: 1,
            exact: true,
        },
    };
    let inside = serde_json::to_value(line(false)).unwrap();
    assert!(inside.get("outside_repo").is_none(), "{inside}");
    let outside = serde_json::to_value(line(true)).unwrap();
    assert_eq!(outside["outside_repo"], true);
    let older: CacheLine = serde_json::from_value(inside).unwrap();
    assert!(!older.outside_repo);
}

#[test]
fn rebuildable_keeps_only_the_names_a_merged_worktree_may_lose() {
    // `keeps_ignored_files` trusts these: widening the list would let a
    // worktree holding a hand-built venv or a coverage report go.
    assert_eq!(
        REBUILDABLE,
        [
            ".gradle",
            ".next",
            ".turbo",
            "__pycache__",
            "build",
            "dist",
            "node_modules",
            "target"
        ]
    );
    for name in [".venv", ".tox", "coverage", ".pytest_cache", ".mypy_cache"] {
        assert!(!rebuildable(name), "{name}");
        assert!(crate::merged_cleanup::keeps_ignored_files(&format!(
            "!! {name}/\n"
        )));
    }
}
