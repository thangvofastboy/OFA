//! The look every action button shares, across Settings, the orchestrator
//! and the app's panels: neutral, the theme's text on its surface with a
//! quiet edge, a step lighter on hover. Colour stays for meaning: a button in
//! the theme's danger tone keeps a faint red wash, so what cannot be undone
//! still reads apart. The one primary action of a view fills with the accent
//! in its own code.
use crate::config::{Theme, mix};
use gpui::{prelude::*, *};

/// `button` dressed in `tone`; greyed and inert-looking while `enabled` is
/// false.
pub(crate) fn tinted(
    button: Stateful<Div>,
    theme: &Theme,
    tone: u32,
    enabled: bool,
) -> Stateful<Div> {
    if !enabled {
        return button
            .opacity(0.5)
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .text_color(rgb(theme.subtext()));
    }
    if tone == theme.danger() {
        return button
            .border_1()
            .border_color(rgb(tone).opacity(0.35))
            .bg(rgb(tone).opacity(0.10))
            .text_color(rgb(tone))
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(tone).opacity(0.20)));
    }
    let hover = theme.hover();
    button
        .border_1()
        .border_color(rgb(mix(theme.surface, theme.foreground, 18)))
        .bg(rgb(theme.surface))
        .text_color(rgb(theme.foreground))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover)))
}

/// The accent's tone for buttons, readable on the chrome.
pub(crate) fn accent(theme: &Theme) -> u32 {
    theme.ink(theme.primary())
}
