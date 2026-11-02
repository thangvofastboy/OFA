//! `[panes]`: how the terminal's panes are drawn around the one in focus.
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Panes {
    /// Lays the background over every pane but the focused one, so the pane
    /// being typed into stands out when a tab is split.
    pub dim_unfocused: bool,
    /// Rings the focused pane in the accent colour when a tab is split.
    pub focus_ring: bool,
}
