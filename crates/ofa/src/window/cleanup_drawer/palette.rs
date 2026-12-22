//! One colour per cleanup group, shared by its row's swatch and its bars in
//! the report, so a bar reads as the row it came from.
use super::rows::Kind;
use crate::{
    cleanup::{FreedGroup as Group, SystemPart as Part},
    config::Theme,
    window::drawer_kit::palette,
};

/// `group`'s place in the shared palette.
fn index(group: Group) -> usize {
    match group {
        Group::Worktrees => 0,
        Group::Caches => 1,
        Group::Docker => 2,
        Group::DevCaches => 3,
        Group::AppCaches => 4,
        Group::TempFiles => 5,
        Group::IdeCaches => 6,
        Group::System(Part::AptCache) => 7,
        Group::System(Part::Packages) => 8,
        Group::System(Part::Snaps) => 9,
        Group::System(Part::Journal) => 10,
        Group::Logs => 11,
        Group::System(Part::RotatedLogs) => 12,
        Group::System(Part::CrashReports) => 13,
        Group::System(Part::Coredumps) => 14,
        Group::System(Part::SnapdCache) => 15,
    }
}

/// `group`'s colour on `theme`.
pub(super) fn color(theme: &Theme, group: Group) -> u32 {
    palette::color(theme, index(group))
}

/// The report groups a drawer group's rows feed, in report order: one
/// each, except the administrator's group, whose commands each have a bar.
pub(super) fn groups_of(kind: Kind) -> impl Iterator<Item = Group> {
    Group::all().filter(move |group| Kind::of(*group) == kind)
}
