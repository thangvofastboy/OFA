//! `[input]`: the text cursor of OFA's own input fields.
use crate::{
    Result,
    caret::{self, Caret, Color, Shape},
};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Input {
    pub cursor_shape: Shape,
    pub cursor_color: Color,
    /// Thickness in logical pixels, 1 to 4.
    pub cursor_width: u8,
    /// How much of a character cell the terminal's block cursor covers, in
    /// percent, 10 to 100. Bars and underlines keep their thickness.
    pub terminal_cursor_width: u8,
    /// Ctrl and the scroll wheel make the terminal's and editor's text
    /// larger or smaller.
    pub ctrl_scroll_zoom: bool,
    /// Each tab keeps the terminal font size it was zoomed to.
    pub zoom_per_tab: bool,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            cursor_shape: Shape::default(),
            cursor_color: Color::default(),
            cursor_width: 1,
            terminal_cursor_width: 100,
            ctrl_scroll_zoom: true,
            zoom_per_tab: false,
        }
    }
}

impl Input {
    pub(super) fn validate(&self) -> Result<()> {
        if !(1..=caret::MAX_WIDTH).contains(&self.cursor_width) {
            return Err(caret::Error::Width(self.cursor_width).into());
        }
        if !(caret::MIN_TERMINAL_WIDTH..=100).contains(&self.terminal_cursor_width) {
            return Err(caret::Error::TerminalWidth(self.terminal_cursor_width).into());
        }
        Ok(())
    }

    /// The cursor the fields paint with.
    pub(crate) fn caret(&self) -> Caret {
        Caret {
            shape: self.cursor_shape,
            color: self.cursor_color,
            width: self.cursor_width,
        }
    }
}
