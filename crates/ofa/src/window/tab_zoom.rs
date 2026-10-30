//! `[input] zoom_per_tab`: each Herdr tab keeps the terminal font size it was
//! zoomed to, and switching tabs puts that size back. A tab never zoomed
//! shows the configured size. The sizes live for the window's session and
//! are bounded, so a long session's closed tabs do not accumulate.
use super::HerdrWindow;
use gpui::Context;
use std::collections::VecDeque;

/// Tabs remembered at once, oldest forgotten first.
const CAPACITY: usize = 128;

#[derive(Debug, Default)]
pub(crate) struct TabZoom {
    /// Each zoomed tab and its size, oldest first.
    sizes: VecDeque<(String, f32)>,
}

impl TabZoom {
    /// Records `tab` at `size`; at `base`, the configured size, it is
    /// forgotten instead.
    pub(crate) fn record(&mut self, tab: &str, size: f32, base: f32) {
        self.sizes.retain(|(id, _)| id != tab);
        if size == base {
            return;
        }
        if self.sizes.len() == CAPACITY {
            self.sizes.pop_front();
        }
        self.sizes.push_back((tab.to_owned(), size));
    }

    /// The size `tab` was left at, or `base`.
    pub(crate) fn size(&self, tab: &str, base: f32) -> f32 {
        self.sizes
            .iter()
            .find_map(|(id, size)| (id == tab).then_some(*size))
            .unwrap_or(base)
    }
}

impl HerdrWindow {
    /// Remembers the size just set for the tab in focus.
    pub(super) fn record_tab_zoom(&mut self) {
        if !self.config.input.zoom_per_tab {
            return;
        }
        let Some(tab) = self
            .live
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.focused_tab_id.clone())
        else {
            return;
        };
        let base = self.configured_terminal_size;
        self.tab_zoom.record(&tab, self.config.terminal.size, base);
    }

    /// Puts back the size `tab`, now in focus, was left at.
    pub(super) fn follow_tab_zoom(&mut self, tab: &str, cx: &mut Context<Self>) {
        if !self.config.input.zoom_per_tab {
            return;
        }
        let size = self.tab_zoom.size(tab, self.configured_terminal_size);
        if size != self.config.terminal.size {
            self.apply_terminal_font_size(size, cx);
        }
    }
}

#[cfg(test)]
mod tests;
