//! Favorite agent control protocol messages (`ofa favorite`).

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum FavoriteOp {
    /// List starred agent pane IDs on the targeted window's active host.
    Status {},
    /// Star or unstar `pane` (or the caller's own pane when absent).
    Set {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
        favorite: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Reply {
    Status { panes: Vec<String> },
    Changed { pane: String, favorite: bool },
}
