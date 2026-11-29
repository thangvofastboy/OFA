use super::*;
use crate::window::cleanup_drawer::palette as colors;
use crate::{cleanup::FreedGroup as Group, config::Theme, contrast::ratio};

/// Every built-in theme; the drawer's background and surface do not
/// change with the contrast setting.
fn themes() -> Vec<(&'static str, Theme)> {
    Theme::BUILTIN_NAMES
        .iter()
        .map(|name| (*name, Theme::builtin(name).unwrap()))
        .collect()
}

#[test]
fn the_themes_cover_light_and_dark_backgrounds() {
    let light =
        |theme: &Theme| ratio(theme.background, 0x000000) > ratio(theme.background, 0xffffff);
    assert!(themes().iter().any(|(_, theme)| light(theme)));
    assert!(themes().iter().any(|(_, theme)| !light(theme)));
}

#[test]
fn every_group_reads_as_a_mark_on_every_chrome_background() {
    for (name, theme) in themes() {
        // Bars and swatches are graphics: WCAG asks 3:1 of them.
        let target = 3.;
        for group in Group::all() {
            let color = colors::color(&theme, group);
            // The active colour is the bars' track.
            for background in [theme.background, theme.surface, theme.active] {
                let got = ratio(color, background);
                assert!(
                    got >= target - 0.01,
                    "{name} {group:?}: {color:06x} on {background:06x} is {got:.2}"
                );
            }
        }
    }
}

fn distance(a: u32, b: u32) -> f32 {
    [16, 8, 0]
        .iter()
        .map(|shift| ((a >> shift) & 255) as f32 - ((b >> shift) & 255) as f32)
        .map(|d| d * d)
        .sum::<f32>()
        .sqrt()
}

#[test]
fn the_groups_stay_apart_after_the_theme_moves_them() {
    for (name, theme) in themes() {
        let painted: Vec<(Group, u32)> = Group::all()
            .map(|group| (group, colors::color(&theme, group)))
            .collect();
        for (i, (a, first)) in painted.iter().enumerate() {
            for (b, second) in &painted[i + 1..] {
                let apart = distance(*first, *second);
                assert!(
                    apart >= 40.,
                    "{name}: {a:?} {first:06x} and {b:?} {second:06x} are {apart:.0} apart"
                );
            }
        }
    }
}

#[test]
fn each_report_group_belongs_to_exactly_one_drawer_group() {
    for group in Group::all() {
        let owners: Vec<rows::Kind> = rows::Kind::ALL
            .iter()
            .copied()
            .filter(|kind| colors::groups_of(*kind).any(|owned| owned == group))
            .collect();
        assert_eq!(owners, [rows::Kind::of(group)], "{group:?}");
    }
    for kind in rows::Kind::ALL {
        assert!(colors::groups_of(*kind).next().is_some(), "{kind:?}");
    }
}
