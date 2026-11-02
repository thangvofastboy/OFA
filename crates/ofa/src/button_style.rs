//! The look every action button shares: its text in a tone, usually the
//! theme's accent, on a faint wash of that tone that deepens on hover, with
//! an edge of it. An action then reads as one at a glance, across Settings,
//! the orchestrator and the app's panels alike.
use crate::config::Theme;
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
    button
        .border_1()
        .border_color(rgb(tone).opacity(0.35))
        .bg(rgb(tone).opacity(0.10))
        .text_color(rgb(tone))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(tone).opacity(0.20)))
}

/// The accent's tone for buttons, readable on the chrome.
pub(crate) fn accent(theme: &Theme) -> u32 {
    theme.ink(theme.primary())
}
