//! A fixed set of hues for a drawer's rows and bars, so a bar reads as the
//! row it came from. Callers pick a hue by index, in their own order.
use crate::config::Theme;

/// Each hue as a light tone for dark themes and a deep one for light
/// themes: spread around the wheel at a similar lightness, so no row
/// outshouts another.
const HUES: &[(u32, u32)] = &[
    (0x6aa5ff, 0x2f6fd6),
    (0xffa05a, 0xc65a00),
    (0x4fd0e0, 0x00849a),
    (0x6fd27a, 0x1f8a3a),
    (0xc39bff, 0x8a4fd0),
    (0xf2d060, 0x9a6a00),
    (0xff8fb0, 0xc23a6a),
    (0xc9a27e, 0x7a5a3a),
    (0xff7b6b, 0xb52a1c),
    (0xb8d860, 0x5f7f00),
    (0xa9b4cc, 0x5c6780),
    (0x8f63ee, 0x3a1093),
    (0xee63e9, 0xb814b2),
    (0x88f2c2, 0x007a62),
    (0xffc8a0, 0x8a3a10),
    (0x9bf288, 0x32b814),
];

/// How many distinct hues there are; a larger index wraps around.
pub(in crate::window) const COUNT: usize = HUES.len();

/// WCAG's minimum for graphics: bars and swatches are marks, not text.
const MARK_RATIO: f32 = 3.;

/// Hue `index` on `theme`: its tone for the theme's lightness, moved only
/// as far as needed to stand 3:1 off the drawer's background, its surface
/// and the bars' track, so a theme the tones do not suit still reads.
pub(in crate::window) fn color(theme: &Theme, index: usize) -> u32 {
    let light = crate::contrast::luminance(theme.background) > 0.5;
    let (dark_theme, light_theme) = HUES[index % COUNT];
    crate::contrast::ink_on_chrome(
        if light { light_theme } else { dark_theme },
        [theme.background, theme.surface, theme.active],
        MARK_RATIO,
    )
}
