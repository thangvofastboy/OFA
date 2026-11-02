//! Ctrl and the scroll wheel make text larger or smaller, as browsers and
//! editors do. A mouse notch is one step; a trackpad's small deltas add up
//! until they make a row's height, so a slow swipe does not jump sizes.
use gpui::{Pixels, ScrollEvent};

/// The wheel's motion not yet spent on a step, in rows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct WheelZoom {
    rest: f32,
}

impl WheelZoom {
    /// Whether `event` asks to zoom: the setting is on and Ctrl alone is held.
    pub(crate) fn wants(enabled: bool, event: &ScrollEvent) -> bool {
        let held = event.modifiers;
        enabled && held.control && !held.alt && !held.shift && !held.platform
    }

    /// The whole steps `event` adds, positive to make text larger. Rolling
    /// the wheel away from you (up) zooms in.
    pub(crate) fn steps(&mut self, event: &ScrollEvent, line_height: Pixels) -> i32 {
        let height = f32::from(line_height).max(1.);
        let rows = f32::from(event.delta.pixel_delta(line_height).y) / height;
        if rows == 0. {
            return 0;
        }
        // A turn the other way starts afresh rather than paying off the rest.
        if rows.signum() != self.rest.signum() {
            self.rest = 0.;
        }
        self.rest += rows;
        let steps = self.rest.trunc();
        self.rest -= steps;
        steps as i32
    }
}

#[cfg(test)]
mod tests;
