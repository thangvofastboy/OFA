//! What the app interface changes in the header and status bar: a hairline
//! parts them from the body instead of a change of shade, and their controls
//! light up as rounded pills rather than full-height cells.

use super::HerdrWindow;
use gpui::{prelude::*, *};

/// Room a status bar pill leaves above and below itself.
pub(super) const PILL_INSET: f32 = 2.;

/// How much of the foreground the hairline mixes into the surface, percent.
const HAIRLINE: u32 = 12;

/// The side of a bar its hairline runs along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Bottom,
    Top,
}

impl HerdrWindow {
    /// In the app interface, the line along `edge` of a bar that parts it
    /// from the body. It lies over the bar's last pixel rather than adding
    /// one, so a header row and the sidebar's row beside it stay level; the
    /// bar must be `relative`.
    pub(crate) fn hairline(&self, edge: Edge) -> Option<Div> {
        if !self.config.interface.is_app() {
            return None;
        }
        let color = crate::config::mix(self.theme.surface, self.theme.foreground, HAIRLINE);
        let line = div().absolute().left_0().right_0().h(px(1.)).bg(rgb(color));
        Some(match edge {
            Edge::Bottom => line.bottom_0(),
            Edge::Top => line.top_0(),
        })
    }

    /// The header's fill: the app interface lays it on the same surface as
    /// the status bar and the tab strips, where the terminal interface lifts
    /// it a shade.
    pub(crate) fn header_fill(&self, lifted: Hsla) -> Hsla {
        match self.config.interface.is_app() {
            true => self.fill().panel(self.theme.surface),
            false => self.fill().tint(lifted),
        }
    }

    /// `item` as a status bar pill in the app interface: shorter than the
    /// bar and rounded, so its hover reads as a button. The terminal
    /// interface keeps it as it is.
    pub(super) fn status_pill<E: Styled>(&self, item: E) -> E {
        if !self.config.interface.is_app() {
            return item;
        }
        item.h(px(self.status_bar_height() - 2. * PILL_INSET))
            .rounded(px(crate::config::corners::control()))
    }
}
