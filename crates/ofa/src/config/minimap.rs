//! `[minimap] show`: the strip beside the focused pane that marks its error
//! rows. Off by default, since a scan asks the daemon for each match in turn.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Minimap {
    pub show: bool,
}
