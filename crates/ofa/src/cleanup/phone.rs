//! What a paired phone reads of the Clean up drawer and asks of it: the
//! lines it may tick, the scan they came from, and why a request was
//! refused. Built by the window from its own state; the remote server only
//! carries them.
use super::{FreedGroup, ItemKind, RunSummary, Size, State};
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;

/// How long a clean up the phone confirmed waits before it starts, so the
/// person at the computer can still cancel it.
pub(crate) const PHONE_DELAY_SECS: u64 = 10;
/// The most item ids one request may name.
pub(crate) const MAX_PHONE_IDS: usize = 300;

/// The scan a phone's list came from, and the window that holds it. A new
/// scan in any window, or another window, makes the list stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ScanRef {
    pub id: u64,
    /// The window's id, opaque to the phone.
    #[serde(serialize_with = "as_text")]
    pub window: u64,
}

fn as_text<S: Serializer>(window: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(window)
}

/// One removable line as the phone shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PhoneLine {
    pub group: FreedGroup,
    /// Its index in the drawer's list, valid only with the scan it came from.
    pub id: usize,
    pub kind: ItemKind,
    pub name: String,
    /// False for what only the computer may remove: system groups,
    /// volumes, containers, and worktrees a pane is open in.
    pub phone: bool,
    pub size: Size,
    pub ticked: bool,
}

/// The latest refusal of a phone's request, as the drawer shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PhoneRefused {
    /// Local time, `HH:MM`.
    pub at: String,
    pub code: &'static str,
    pub device: String,
    pub message: String,
}

/// What `GET /api/cleanup` reads; the remote server adds the setting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PhoneView {
    /// The SSH device the scan ran on; absent for this computer. The
    /// phone only reads such a scan: its removal is confirmed at the
    /// computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub lines: Vec<PhoneLine>,
    /// Lines per group that the computer lists and the phone is not sent.
    pub more: BTreeMap<FreedGroup, usize>,
    pub refused: Option<PhoneRefused>,
    pub report: Option<RunSummary>,
    /// `None` until a scan finished in the drawer.
    pub scan: Option<ScanRef>,
    pub state: State,
}

/// A phone's confirmed pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PhoneRequest {
    /// The phone's name, untrusted: the window cleans and clips it.
    pub device: String,
    pub ids: Vec<usize>,
    pub scan: ScanRef,
}

/// Why a phone's request was not taken, or a waiting clean up did not start.
#[derive(Debug, thiserror::Error)]
pub enum PhoneRefusal {
    // keep-sorted start
    #[error("a clean up is waiting, running, or being confirmed at the computer")]
    Busy,
    #[error("the list changed; review it again")]
    Changed,
    #[error("{0} can only be removed at the computer")]
    ComputerOnly(String),
    #[error("no items were picked")]
    Empty,
    #[error("no clean up is waiting to start")]
    NothingPending,
    #[error("the window does not show this computer's own Herdr session")]
    NotLocal,
    #[error("the removal could not start")]
    NotStarted,
    #[error("{0} is open in a terminal pane now")]
    Open(String),
    #[error("Confirm a clean up on an SSH device at the computer")]
    SshDevice,
    #[error("{0} items are more than one request may name")]
    TooMany(usize),
    #[error("item {0} is not in the list")]
    Unknown(usize),
    #[error("the worktree {0} can no longer be removed from the phone")]
    Workspace(String),
    // keep-sorted end
}

impl PhoneRefusal {
    /// The reply's `code`.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::Busy | Self::NotStarted => "busy",
            Self::Changed => "changed",
            Self::ComputerOnly(_) | Self::Open(_) | Self::Unknown(_) | Self::Workspace(_) => {
                "not_allowed"
            }
            Self::Empty | Self::TooMany(_) => "bad_request",
            Self::NotLocal => "not_local",
            Self::NothingPending => "nothing_pending",
            Self::SshDevice => "ssh_device",
        }
    }
}
