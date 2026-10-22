#![allow(dead_code)]

//! Picture-in-Picture (PiP) floating terminal panes and glass sticky overlays.
//!
//! Allows detaching any pane into an independent, always-on-top floating window
//! with adjustable transparency, click-through pass-through, and snap-to-corner anchors.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Corner anchor points for snapping floating panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Configuration and geometry for a floating PiP window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PipConfig {
    pub pane_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Transparency factor (0.2 minimum up to 1.0 fully opaque).
    pub opacity: f32,
    /// When true, mouse clicks pass through to underlying content.
    pub click_through: bool,
    pub pinned_corner: Option<SnapCorner>,
}

impl PipConfig {
    pub fn new(pane_id: impl Into<String>, width: f32, height: f32) -> Self {
        Self {
            pane_id: pane_id.into(),
            x: 50.0,
            y: 50.0,
            width: width.max(200.0),
            height: height.max(150.0),
            opacity: 0.85,
            click_through: false,
            pinned_corner: None,
        }
    }

    pub fn set_opacity(&mut self, val: f32) {
        self.opacity = val.clamp(0.2, 1.0);
    }

    /// Snaps geometry to one of four corners given container dimensions.
    pub fn snap_to_corner(
        &mut self,
        corner: SnapCorner,
        container_w: f32,
        container_h: f32,
        margin: f32,
    ) {
        self.pinned_corner = Some(corner);
        match corner {
            SnapCorner::TopLeft => {
                self.x = margin;
                self.y = margin;
            }
            SnapCorner::TopRight => {
                self.x = (container_w - self.width - margin).max(0.0);
                self.y = margin;
            }
            SnapCorner::BottomLeft => {
                self.x = margin;
                self.y = (container_h - self.height - margin).max(0.0);
            }
            SnapCorner::BottomRight => {
                self.x = (container_w - self.width - margin).max(0.0);
                self.y = (container_h - self.height - margin).max(0.0);
            }
        }
    }
}

/// Manager tracking active floating PiP panes.
#[derive(Clone, Debug, Default)]
pub struct PipManager {
    floating_panes: Vec<PipConfig>,
}

impl PipManager {
    pub fn new() -> Self {
        Self {
            floating_panes: Vec::new(),
        }
    }

    pub fn attach_floating(&mut self, config: PipConfig) {
        if let Some(existing) = self
            .floating_panes
            .iter_mut()
            .find(|p| p.pane_id == config.pane_id)
        {
            *existing = config;
        } else {
            self.floating_panes.push(config);
        }
    }

    pub fn detach_floating(&mut self, pane_id: &str) -> bool {
        let prev = self.floating_panes.len();
        self.floating_panes.retain(|p| p.pane_id != pane_id);
        self.floating_panes.len() < prev
    }

    pub fn get(&self, pane_id: &str) -> Option<&PipConfig> {
        self.floating_panes.iter().find(|p| p.pane_id == pane_id)
    }

    pub fn len(&self) -> usize {
        self.floating_panes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.floating_panes.is_empty()
    }
}
