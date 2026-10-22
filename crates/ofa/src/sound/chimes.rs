#![allow(dead_code)]

//! Audio chimes and sound effects for terminal and agent events.

use serde::{Deserialize, Serialize};

/// Audio cues triggered by developer actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioCue {
    KeyClick,
    BuildSuccess,
    BuildFailure,
    BellChime,
    AgentAttention,
}

impl AudioCue {
    /// Human-readable sound profile description.
    pub fn description(&self) -> &'static str {
        match self {
            Self::KeyClick => "Mechanical keyboard click feedback",
            Self::BuildSuccess => "Pleasant major-chord completion chime",
            Self::BuildFailure => "Subtle low-frequency error buzz",
            Self::BellChime => "Terminal bell acoustic ring",
            Self::AgentAttention => "Two-tone gentle notification ping",
        }
    }

    /// Whether this sound cue is enabled by default.
    pub fn default_enabled(&self) -> bool {
        match self {
            Self::KeyClick => false, // Opt-in
            Self::BuildSuccess | Self::BuildFailure | Self::BellChime | Self::AgentAttention => {
                true
            }
        }
    }
}
