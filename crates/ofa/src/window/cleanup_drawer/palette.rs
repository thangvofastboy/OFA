//! One colour per cleanup group, shared by its row's swatch and its bars in
//! the report, so a bar reads as the row it came from.
use super::rows::Kind;
use crate::{
    cleanup::{FreedGroup as Group, SystemPart as Part},
    config::Theme,
};

/// The fixed hue of `group`, as a light tone for dark themes and a deep
/// one for light themes: spread around the wheel at a similar lightness, so
/// no group outshouts another.
fn hue(group: Group, light: bool) -> u32 {
    let (dark_theme, light_theme) = match group {
        Group::Worktrees => (0x6aa5ff, 0x2f6fd6),
        Group::Caches => (0xffa05a, 0xc65a00),
        Group::Docker => (0x4fd0e0, 0x00849a),
        Group::DevCaches => (0x6fd27a, 0x1f8a3a),
        Group::AppCaches => (0xc39bff, 0x8a4fd0),
        Group::TempFiles => (0xf2d060, 0x9a6a00),
        Group::IdeCaches => (0xff8fb0, 0xc23a6a),
        Group::System(Part::AptCache) => (0xc9a27e, 0x7a5a3a),
        Group::System(Part::Packages) => (0xff7b6b, 0xb52a1c),
        Group::System(Part::Snaps) => (0xb8d860, 0x5f7f00),
        Group::System(Part::Journal) => (0xa9b4cc, 0x5c6780),
    };
    if light { light_theme } else { dark_theme }
}

/// WCAG's minimum for graphics: bars and swatches are marks, not text.
const MARK_RATIO: f32 = 3.;

/// `group`'s colour on `theme`: its tone for the theme's lightness, moved
/// only as far as needed to stand 3:1 off the drawer's background, its
/// surface and the bars' track, so a theme the tones do not suit still
/// reads.
pub(super) fn color(theme: &Theme, group: Group) -> u32 {
    let light = crate::contrast::luminance(theme.background) > 0.5;
    crate::contrast::ink_on_chrome(
        hue(group, light),
        [theme.background, theme.surface, theme.active],
        MARK_RATIO,
    )
}

/// The report groups a drawer group's rows feed, in report order: one
/// each, except the administrator's group, whose commands each have a bar.
pub(super) fn groups_of(kind: Kind) -> impl Iterator<Item = Group> {
    Group::all().filter(move |group| Kind::of(*group) == kind)
}
