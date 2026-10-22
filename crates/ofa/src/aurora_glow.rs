#![allow(dead_code)]

//! Aurora Ambient Border Glow and fluid GPU shader animation controller.
//!
//! Generates real-time ambient lighting gradients, soft breathing pulses for AI agents,
//! emerald success ripples, and red alert flashes around active terminal panes.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Dynamic ambient glow animation state for a pane or window border.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum GlowState {
    /// Subdued steady ambient border.
    Idle,
    /// Gentle rhythmic breathing pulse while AI Agent is thinking / working.
    Thinking { pulse_speed_hz: f32 },
    /// Brief emerald shimmer when a build, test, or task completes.
    Success { elapsed_ms: u32, duration_ms: u32 },
    /// Soft pulsing amber/red warning when errors or broken tests are detected.
    Alert { severity: u8 },
}

impl Default for GlowState {
    fn default() -> Self {
        Self::Idle
    }
}

/// RGBA color representation (values 0.0 to 1.0).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlowRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl GlowRgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }
}

/// Controller calculating dynamic border glow properties at timestamp `t_seconds`.
#[derive(Clone, Debug, Default)]
pub struct AuroraGlowController {
    pub state: GlowState,
    pub border_width_px: f32,
}

impl AuroraGlowController {
    pub fn new() -> Self {
        Self {
            state: GlowState::Idle,
            border_width_px: 2.0,
        }
    }

    /// Calculates current glow color based on animation state and elapsed time.
    pub fn current_glow(&self, t_seconds: f32) -> GlowRgba {
        match self.state {
            GlowState::Idle => GlowRgba::new(0.3, 0.4, 0.6, 0.15),
            GlowState::Thinking { pulse_speed_hz } => {
                // Smooth sine wave breathing: oscillating between 0.3 and 0.85 opacity
                let phase = (t_seconds * pulse_speed_hz * std::f32::consts::TAU).sin();
                let alpha = 0.3 + 0.35 * (phase + 1.0);
                // Violet / electric purple
                GlowRgba::new(0.65, 0.25, 0.95, alpha)
            }
            GlowState::Success {
                elapsed_ms,
                duration_ms,
            } => {
                let progress = (elapsed_ms as f32 / duration_ms.max(1) as f32).clamp(0.0, 1.0);
                let alpha = (1.0 - progress) * 0.75;
                // Emerald green shimmer
                GlowRgba::new(0.1, 0.85, 0.45, alpha)
            }
            GlowState::Alert { severity } => {
                let factor = (severity as f32 / 10.0).clamp(0.4, 1.0);
                let phase = (t_seconds * 3.0 * std::f32::consts::TAU).sin();
                let alpha = factor * (0.4 + 0.3 * (phase + 1.0));
                // Amber-red warning
                GlowRgba::new(0.95, 0.25, 0.15, alpha)
            }
        }
    }

    pub fn set_thinking(&mut self) {
        self.state = GlowState::Thinking {
            pulse_speed_hz: 0.5,
        };
    }

    pub fn set_success(&mut self) {
        self.state = GlowState::Success {
            elapsed_ms: 0,
            duration_ms: 1500,
        };
    }

    pub fn set_alert(&mut self, severity: u8) {
        self.state = GlowState::Alert { severity };
    }

    pub fn set_idle(&mut self) {
        self.state = GlowState::Idle;
    }
}
