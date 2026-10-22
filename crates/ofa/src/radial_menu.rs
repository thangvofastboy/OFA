#![allow(dead_code)]

//! Cyberpunk 8-directional Radial Action Wheel for instantaneous mouse flicks.
//!
//! Spawns a floating circular action palette centered at the mouse cursor.
//! Allows rapid triggering of split panes, AI ask, scratchpad, git canvas,
//! and emergency controls without aiming at traditional toolbar buttons.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Action item on the radial menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadialAction {
    pub id: String,
    pub label: String,
    pub icon_name: String,
    /// Target sector index (0 to 7 corresponding to 45-degree slices starting North).
    pub sector_index: u8,
}

impl RadialAction {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        icon_name: impl Into<String>,
        sector_index: u8,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon_name: icon_name.into(),
            sector_index: sector_index % 8,
        }
    }
}

/// Cyberpunk 8-directional radial wheel state and hit-testing calculator.
#[derive(Clone, Debug)]
pub struct RadialWheel {
    pub center_x: f32,
    pub center_y: f32,
    pub inner_deadzone_radius: f32,
    pub outer_radius: f32,
    pub actions: Vec<RadialAction>,
}

impl Default for RadialWheel {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_y: 0.0,
            inner_deadzone_radius: 30.0,
            outer_radius: 140.0,
            actions: vec![
                RadialAction::new("split_right", "Split Right", "split-horizontal", 0), // North (Up)
                RadialAction::new("scratchpad", "Scratchpad", "notebook", 1), // North-East
                RadialAction::new("ask_ai", "Ask AI Error", "sparkles", 2),   // East (Right)
                RadialAction::new("voice_input", "Voice Record", "mic", 3),   // South-East
                RadialAction::new("git_canvas", "Git Canvas", "git-branch", 4), // South (Down)
                RadialAction::new("emergency_stop", "Stop All", "octagon-alert", 5), // South-West
                RadialAction::new("toggle_zen", "Zen Mode", "eye-off", 6),    // West (Left)
                RadialAction::new("new_tab", "New Tab", "plus", 7),           // North-West
            ],
        }
    }
}

impl RadialWheel {
    pub fn new(center_x: f32, center_y: f32) -> Self {
        let mut wheel = Self::default();
        wheel.center_x = center_x;
        wheel.center_y = center_y;
        wheel
    }

    /// Determines which sector the mouse is pointing at, or None if within deadzone or outside radius.
    pub fn hit_test_sector(&self, mouse_x: f32, mouse_y: f32) -> Option<u8> {
        let dx = mouse_x - self.center_x;
        let dy = mouse_y - self.center_y;
        let dist = (dx * dx + dy * dy).sqrt();

        if dist < self.inner_deadzone_radius || dist > self.outer_radius {
            return None;
        }

        // Angle in radians: North is -Y. atan2(dx, -dy) gives 0 at North, clockwise.
        let mut angle = dx.atan2(-dy);
        if angle < 0.0 {
            angle += std::f32::consts::TAU;
        }

        // 8 sectors: each is 45 degrees (TAU / 8)
        // Offset by 22.5 degrees (TAU / 16) so Sector 0 is centered directly at North
        let slice = std::f32::consts::TAU / 8.0;
        let sector = (((angle + (slice / 2.0)) % std::f32::consts::TAU) / slice).floor() as u8;
        Some(sector % 8)
    }

    /// Returns the active action for the hovered sector, if any.
    pub fn action_at_mouse(&self, mouse_x: f32, mouse_y: f32) -> Option<&RadialAction> {
        let sector = self.hit_test_sector(mouse_x, mouse_y)?;
        self.actions.iter().find(|a| a.sector_index == sector)
    }
}
