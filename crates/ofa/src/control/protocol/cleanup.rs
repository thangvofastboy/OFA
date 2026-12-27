//! The Clean up drawer: opening it, and reading what it holds. Reading never
//! starts a scan or opens anything; deleting has no request at all, since it
//! stays behind the drawer's own confirmation. `auto` reads what automatic
//! clean up is set to and has done; nothing turns it on from here.
mod auto;

pub(crate) use auto::{AutoStatus, NextRun, ScopeState};
#[cfg(test)]
pub(crate) use auto::{REPLY_ITEM_BYTES, REPLY_ITEMS, Running};

use crate::cleanup::State;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum CleanupOp {
    /// What automatic clean up is set to, its next run, the run in
    /// progress, and its history. App-global; it reads, never changes. A
    /// struct with no fields, so a field sent with it is refused.
    Auto {},
    /// Open the drawer, which scans. An open drawer is left as it is: closing
    /// and reopening it would cancel a scan or removal that is running.
    Open,
    /// The drawer's state, waiting up to `wait_seconds` for a scan or removal
    /// to finish.
    Status {
        #[serde(default)]
        wait_seconds: u64,
    },
}

impl CleanupOp {
    #[cfg(any(unix, test))]
    pub(crate) fn wait_seconds(&self) -> u64 {
        match self {
            Self::Status { wait_seconds } => *wait_seconds,
            Self::Auto {} | Self::Open => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Reply {
    Auto {
        status: Box<AutoStatus>,
    },
    Opened {
        /// The drawer was open already, and was left alone.
        already_open: bool,
    },
    Status {
        /// The drawer is hidden while what it runs goes on; an app before
        /// this field sends none.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hidden: bool,
        /// The SSH device the drawer's scan ran on; absent for this machine
        /// and from an app before this field.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
        state: State,
    },
}

#[cfg(test)]
mod tests;
