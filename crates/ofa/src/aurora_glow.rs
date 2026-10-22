//! Aurora Ambient Border Glow and fluid GPU shader animation controller.
//!
//! Generates real-time ambient lighting gradients, soft breathing pulses for AI agents,
//! emerald success ripples, and red alert flashes around active terminal panes.

use herdr_client::protocol::AgentStatus;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

/// Dynamic ambient glow animation state for a pane or window border.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum GlowState {
    /// Subdued steady ambient border.
    #[default]
    Idle,
    /// Gentle rhythmic breathing pulse while AI Agent is thinking / working.
    Thinking { pulse_speed_hz: f32 },
    /// Brief emerald shimmer when a build, test, or task completes.
    Success { elapsed_ms: u32, duration_ms: u32 },
    /// Soft pulsing amber/red warning when errors or broken tests are detected.
    Alert { severity: u8 },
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
}

impl AuroraGlowController {
    pub fn new() -> Self {
        Self {
            state: GlowState::Idle,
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
}

/// How long a finished agent's glow takes to fade.
const SUCCESS_FADE: Duration = Duration::from_millis(2500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Working,
    Blocked,
    Done,
}

/// The glow of one pane. Its color depends on the moment it is painted, so
/// the painter asks for it each frame with [`PaneGlow::color_at`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PaneGlow {
    pub(crate) pane_id: String,
    kind: Kind,
    /// When the pane's status began.
    since: Instant,
    /// The tracker's start: pulses keep one phase across panes.
    origin: Instant,
}

impl PaneGlow {
    /// The glow color at `now`, or none once a finished agent's glow has faded.
    pub(crate) fn color_at(&self, now: Instant) -> Option<GlowRgba> {
        let seconds = now.saturating_duration_since(self.origin).as_secs_f32();
        let state = match self.kind {
            Kind::Working => GlowState::Thinking {
                pulse_speed_hz: 0.5,
            },
            Kind::Blocked => GlowState::Alert { severity: 7 },
            Kind::Done => {
                let elapsed = now.saturating_duration_since(self.since);
                if elapsed >= SUCCESS_FADE {
                    return None;
                }
                GlowState::Success {
                    elapsed_ms: elapsed.as_millis() as u32,
                    duration_ms: SUCCESS_FADE.as_millis() as u32,
                }
            }
        };
        let controller = AuroraGlowController {
            state,
            ..AuroraGlowController::new()
        };
        Some(controller.current_glow(seconds))
    }
}

/// Turns each pane's agent status into a glow. It remembers when a status
/// began, so a finished agent's glow fades from that moment.
#[derive(Debug)]
pub(crate) struct Tracker {
    origin: Instant,
    seen: HashMap<String, (AgentStatus, Instant)>,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
            seen: HashMap::new(),
        }
    }
}

impl Tracker {
    /// The glows for `panes` at `now`. Panes no longer listed are forgotten;
    /// idle and unknown panes, and finished ones whose glow has faded, have none.
    pub(crate) fn glows<'a>(
        &mut self,
        panes: impl IntoIterator<Item = (&'a str, AgentStatus)>,
        now: Instant,
    ) -> Vec<PaneGlow> {
        let mut current = HashMap::new();
        let mut glows = Vec::new();
        for (pane_id, status) in panes {
            let since = match self.seen.get(pane_id) {
                Some(&(before, since)) if before == status => since,
                _ => now,
            };
            current.insert(pane_id.to_owned(), (status, since));
            let kind = match status {
                AgentStatus::Working => Kind::Working,
                AgentStatus::Blocked => Kind::Blocked,
                AgentStatus::Done => Kind::Done,
                AgentStatus::Idle | AgentStatus::Unknown => continue,
            };
            let glow = PaneGlow {
                pane_id: pane_id.to_owned(),
                kind,
                since,
                origin: self.origin,
            };
            if glow.color_at(now).is_some() {
                glows.push(glow);
            }
        }
        self.seen = current;
        glows
    }
}
