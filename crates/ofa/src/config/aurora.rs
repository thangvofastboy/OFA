//! `[aurora]`: a soft glow around the panes whose agent is working, blocked
//! or finished. Off by default: it redraws every frame while one pulses.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Aurora {
    pub show: bool,
}
