#![allow(dead_code)]

//! HUD Mini-Map and Semantic Heatmap Radar for terminal scrollbacks.
//!
//! Visualizes massive terminal history (10k-100k lines) as a condensed GPU-rendered
//! semantic strip, highlighting errors in red, warnings in yellow, test successes
//! in green, and allowing instant jump navigation on click.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Semantic category of a highlight line on the minimap radar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MinimapTag {
    Error,
    Warning,
    Success,
    AgentChange,
    Normal,
}

impl MinimapTag {
    /// Associated UI color in RGB hex.
    pub fn color_hex(&self) -> &'static str {
        match self {
            Self::Error => "#ef4444",       // Red
            Self::Warning => "#f59e0b",     // Amber
            Self::Success => "#10b981",     // Emerald
            Self::AgentChange => "#8b5cf6", // Purple
            Self::Normal => "#4b5563",      // Muted gray
        }
    }
}

/// A marked position in the scrollback buffer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimapMarker {
    pub line: usize,
    pub tag: MinimapTag,
}

/// Strip aggregator compressing scrollback line ranges into vertical visual buckets.
#[derive(Clone, Debug)]
pub struct MinimapRadar {
    pub total_lines: usize,
    pub markers: Vec<MinimapMarker>,
    pub strip_height_px: f32,
}

impl MinimapRadar {
    pub fn new(total_lines: usize, strip_height_px: f32) -> Self {
        Self {
            total_lines: total_lines.max(1),
            markers: Vec::new(),
            strip_height_px: strip_height_px.max(50.0),
        }
    }

    /// Scans a line's text content and classifies its semantic tag.
    pub fn scan_and_add_line(&mut self, line_idx: usize, content: &str) {
        let lower = content.to_ascii_lowercase();
        let tag = if lower.contains("error") || lower.contains("failed") || lower.contains("panic")
        {
            MinimapTag::Error
        } else if lower.contains("warn") || lower.contains("unstable") {
            MinimapTag::Warning
        } else if lower.contains("ok") || lower.contains("success") || lower.contains("passed") {
            MinimapTag::Success
        } else if lower.contains("agent") || lower.contains("claude") {
            MinimapTag::AgentChange
        } else {
            MinimapTag::Normal
        };

        if tag != MinimapTag::Normal {
            self.markers.push(MinimapMarker {
                line: line_idx,
                tag,
            });
        }
    }

    /// Converts a scrollback line index into a vertical pixel offset on the strip.
    pub fn line_to_pixel_y(&self, line: usize) -> f32 {
        let fraction = line.min(self.total_lines) as f32 / self.total_lines as f32;
        fraction * self.strip_height_px
    }

    /// Translates a mouse click at `pixel_y` on the minimap into target scrollback line.
    pub fn pixel_y_to_line(&self, pixel_y: f32) -> usize {
        let fraction = (pixel_y / self.strip_height_px).clamp(0.0, 1.0);
        ((fraction * self.total_lines as f32).round() as usize).min(self.total_lines)
    }

    /// Returns all markers of a specific severity tag.
    pub fn markers_by_tag(&self, tag: MinimapTag) -> Vec<&MinimapMarker> {
        self.markers.iter().filter(|m| m.tag == tag).collect()
    }
}
