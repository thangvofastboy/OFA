//! The radial action wheel: eight actions around the pointer, opened by the
//! "Radial Wheel" command and picked with a flick or a click. This module is
//! the geometry; `window/radial.rs` draws it and runs the picked action.

#[cfg(test)]
mod tests;

/// A distance, in logical pixels, inside which nothing is picked.
pub(crate) const DEADZONE: f32 = 30.;
/// A distance past which nothing is picked either.
pub(crate) const RADIUS: f32 = 140.;

/// What a sector does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RadialAction {
    NewTab,
    Notes,
    Files,
    ReviewChanges,
    SplitDown,
    Palette,
    ZenMode,
    SplitRight,
}

impl RadialAction {
    /// The actions clockwise from North: sector 0 is straight up.
    pub(crate) const ALL: [Self; 8] = [
        Self::SplitRight,
        Self::Notes,
        Self::Files,
        Self::ReviewChanges,
        Self::SplitDown,
        Self::Palette,
        Self::ZenMode,
        Self::NewTab,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::NewTab => crate::i18n::tr("New tab"),
            Self::Notes => crate::i18n::tr("Notes"),
            Self::Files => crate::i18n::tr("Project files"),
            Self::ReviewChanges => crate::i18n::tr("Review changes"),
            Self::SplitDown => crate::i18n::tr("Split down"),
            Self::Palette => crate::i18n::tr("Command palette"),
            Self::ZenMode => crate::i18n::tr("Zen mode"),
            Self::SplitRight => crate::i18n::tr("Split right"),
        }
    }
}

/// A wheel centered where the pointer was when it opened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RadialWheel {
    pub(crate) center_x: f32,
    pub(crate) center_y: f32,
}

impl RadialWheel {
    pub(crate) fn new(center_x: f32, center_y: f32) -> Self {
        Self { center_x, center_y }
    }

    /// The sector under `(x, y)`, or none inside the dead zone or past the rim.
    pub(crate) fn sector_at(&self, x: f32, y: f32) -> Option<usize> {
        let dx = x - self.center_x;
        let dy = y - self.center_y;
        let distance = dx.hypot(dy);
        if !distance.is_finite() || !(DEADZONE..=RADIUS).contains(&distance) {
            return None;
        }
        // Clockwise from North, which is -y.
        let angle = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
        let slice = std::f32::consts::TAU / RadialAction::ALL.len() as f32;
        // Half a slice of offset centers sector 0 on North.
        Some((((angle + slice / 2.) / slice) as usize) % RadialAction::ALL.len())
    }

    pub(crate) fn action_at(&self, x: f32, y: f32) -> Option<RadialAction> {
        self.sector_at(x, y).map(|sector| RadialAction::ALL[sector])
    }
}
