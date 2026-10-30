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
    /// Each launch runs `herdr update` when a newer Herdr is out. On by
    /// default, as the user asked; it is the one time the app changes Herdr
    /// without a click, and turning it off brings back the dialog's button.
    pub herdr: bool,
    /// Each launch updates the installed Herdr and Claude Code plugins. On
    /// by default.
    pub extensions: bool,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self {
            channel: UpdateChannel::default(),
            auto: true,
            herdr: true,
            extensions: true,
        }
    }
}
