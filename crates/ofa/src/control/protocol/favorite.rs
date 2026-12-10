//! Favorite agents: the panes starred on the window's host, and starring or
//! unstarring one. Favorites live in this app (`agent_favorites`), so the
//! window acts at once and nothing reaches the daemon.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum FavoriteOp {
    /// Star or unstar the agent in `pane`, or in the caller's own pane.
    Set {
        favorite: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
    },
    /// The panes starred on the window's host. A struct variant, so
    /// `deny_unknown_fields` refuses extra fields, which a unit variant skips.
    Status {},
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Reply {
    Changed {
        favorite: bool,
        pane: String,
    },
    /// At most `agent_favorites::MAX_FAVORITES` panes, the oldest first.
    Status {
        panes: Vec<String>,
    },
}

#[cfg(test)]
mod tests;
