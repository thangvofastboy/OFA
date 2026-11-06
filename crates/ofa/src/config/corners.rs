//! Shared logical-pixel radii for native-style chrome, independent of the
//! terminal grid. Small badges/keycaps retain a tighter curve than controls.
//! Generous by default: soft corners read as calm, and every surface shares
//! these three so nothing looks sharper than its neighbour. `corner_radius`
//! scales all three together, from square (0%) to twice as round (200%).
use std::sync::atomic::{AtomicU16, Ordering};

const PANEL: f32 = 16.;
const CONTROL: f32 = 12.;
const SMALL: f32 = 8.;

/// The percent the radii are drawn at, as `corner_radius` sets it.
pub(crate) const RANGE: std::ops::RangeInclusive<u16> = 0..=200;
pub(crate) const DEFAULT_PERCENT: u16 = 100;

static PERCENT: AtomicU16 = AtomicU16::new(DEFAULT_PERCENT);

pub(crate) fn scaled(radius: f32) -> f32 {
    at(radius, PERCENT.load(Ordering::Relaxed))
}

/// `radius` drawn at `percent`, held to [`RANGE`].
fn at(radius: f32, percent: u16) -> f32 {
    radius * f32::from(percent.min(*RANGE.end())) / 100.
}

/// Panels, cards, dialogs and drawers.
pub(crate) fn panel() -> f32 {
    scaled(PANEL)
}

/// Buttons, fields and rows.
pub(crate) fn control() -> f32 {
    scaled(CONTROL)
}

/// Badges, keycaps and swatches.
pub(crate) fn small() -> f32 {
    scaled(SMALL)
}

/// Draws every corner at `percent` of its default radius. Called where a
/// loaded config takes effect, not by parsing.
pub(crate) fn set_percent(percent: u16) {
    PERCENT.store(percent, Ordering::Relaxed);
}

#[cfg(test)]
mod tests;
