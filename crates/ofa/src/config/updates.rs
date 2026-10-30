//! `[updates]`: which published releases the in-app updater offers.
pub use crate::updater::UpdateChannel;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UpdatesConfig {
    pub channel: UpdateChannel,
    /// Each launch downloads, installs and restarts into a newer release on
    /// its own; later checks only download it. See `updater::auto`.
    pub auto: bool,
    /// Each launch runs `herdr update` when the daemon reports a newer Herdr.
    /// Off by default: it is the one time the app changes Herdr unasked.
    pub herdr: bool,
    /// Each launch updates the installed Herdr and Claude Code plugins.
    /// Off by default.
    pub extensions: bool,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self {
            channel: UpdateChannel::default(),
            auto: true,
            herdr: false,
            extensions: false,
        }
    }
}
