//! The look every floating surface shares (menus, pickers, popovers, hover
//! cards, dialogs and drawers): the theme's surface, a hairline edge drawn
//! from its own text rather than the louder `active` tone, the panel radius,
//! and a soft two-layer shadow that lifts it off the terminal. Colors come
//! from the theme, so every theme keeps its own palette.
use crate::config::{Theme, corners, mix};
use gpui::{prelude::*, *};

/// `surface` dressed as a popup. Callers keep their own size, padding and
/// layout; a drawer or a tight hover card may override the radius afterwards.
pub(crate) fn popup<E: Styled>(surface: E, theme: &Theme) -> E {
    surface
        .rounded(px(corners::panel()))
        .border_1()
        .border_color(rgb(hairline(theme)))
        .bg(rgb(theme.surface))
        .shadow(shadow())
}

/// The dim layer behind a drawer; a click on it closes the drawer.
pub(crate) const SCRIM: Hsla = Hsla {
    h: 0.,
    s: 0.,
    l: 0.,
    a: 0.32,
};

/// `panel` dressed as a right-side drawer: surface, a hairline on its open
/// (left) side only, the popup shadow and rounded leading corners. Its right
/// edge stays square against the right bar. GPUI masks are rectangles, so
/// children are not clipped to the radius: a row with a background at the
/// drawer's left edge would square the corner again.
pub(crate) fn drawer_panel<E: Styled>(panel: E, theme: &Theme) -> E {
    panel
        .bg(rgb(theme.surface))
        .border_l_1()
        .border_color(rgb(hairline(theme)))
        .shadow(shadow())
        .rounded_tl(px(corners::panel()))
        .rounded_bl(px(corners::panel()))
}

/// The popup's edge: a faint step from the surface toward its text.
pub(crate) fn hairline(theme: &Theme) -> u32 {
    mix(theme.surface, theme.foreground, 14)
}

/// A tight contact shadow under a wide soft one.
pub(crate) fn shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(0., 0., 0., 0.18),
            offset: point(px(0.), px(1.)),
            blur_radius: px(3.),
            spread_radius: px(0.),
            inset: false,
        },
        BoxShadow {
            color: hsla(0., 0., 0., 0.28),
            offset: point(px(0.), px(12.)),
            blur_radius: px(32.),
            spread_radius: px(-4.),
            inset: false,
        },
    ]
}

#[cfg(test)]
mod tests;
