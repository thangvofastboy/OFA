#![allow(dead_code)]

//! Zen Focus Mode and backdrop dimming controller.
//!
//! Enhances deep programming concentration by dimming and softly blurring
//! all non-focused panes, background tabs, and distracting terminal logs,
//! keeping only the developer's active workspace vividly illuminated.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Configuration options for Zen focus mode.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZenConfig {
    /// Active state of Zen focus mode.
    pub enabled: bool,
    /// Dimming factor for unfocused panes (e.g. 0.25 = 75% dimmed).
    pub unfocused_opacity: f32,
    /// Backdrop blur radius in pixels applied to background panes.
    pub blur_radius_px: f32,
    /// Automatically dim surrounding panes when typing begins.
    pub auto_dim_on_typing: bool,
}

impl Default for ZenConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            unfocused_opacity: 0.25,
            blur_radius_px: 8.0,
            auto_dim_on_typing: true,
        }
    }
}

/// Pane visual appearance calculated by the Zen mode engine.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaneZenStyle {
    pub opacity: f32,
    pub blur_radius_px: f32,
    pub is_focused: bool,
}

/// Zen focus manager keeping track of the active pane and computing rendering styles.
#[derive(Clone, Debug, Default)]
pub struct ZenManager {
    pub config: ZenConfig,
    pub focused_pane_id: Option<String>,
}

impl ZenManager {
    pub fn new(config: ZenConfig) -> Self {
        Self {
            config,
            focused_pane_id: None,
        }
    }

    pub fn toggle(&mut self) -> bool {
        self.config.enabled = !self.config.enabled;
        self.config.enabled
    }

    pub fn set_focused_pane(&mut self, pane_id: impl Into<String>) {
        self.focused_pane_id = Some(pane_id.into());
    }

    /// Computes the visual style (opacity, blur) for a given pane ID.
    pub fn style_for_pane(&self, pane_id: &str) -> PaneZenStyle {
        if !self.config.enabled {
            return PaneZenStyle {
                opacity: 1.0,
                blur_radius_px: 0.0,
                is_focused: self.focused_pane_id.as_deref() == Some(pane_id),
            };
        }

        let is_focused = self.focused_pane_id.as_deref() == Some(pane_id);
        if is_focused {
            PaneZenStyle {
                opacity: 1.0,
                blur_radius_px: 0.0,
                is_focused: true,
            }
        } else {
            PaneZenStyle {
                opacity: self.config.unfocused_opacity,
                blur_radius_px: self.config.blur_radius_px,
                is_focused: false,
            }
        }
    }
}
