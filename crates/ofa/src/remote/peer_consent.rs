//! Whether this computer serves a peer PC on its loopback. The `peer_link`
//! key counts only with the confirmation the Settings dialog keeps in
//! `<state_dir>/remote-peer.json`, so a config edit alone opens nothing, and
//! any turn-off clears that confirmation.
use super::{config::Settings, http::Listener};
use serde::{Deserialize, Serialize};
use std::{net::SocketAddr, path::Path};

/// Why the peer listener cannot be set up as configured.
#[derive(Debug, thiserror::Error)]
pub enum PeerError {
    // keep-sorted start
    #[error("peer_link needs peer_port when port is 65535")]
    Overflow,
    #[error("peer_port must differ from port")]
    SameAsPort,
    #[error("peer_port 0 is not a port")]
    Zero,
    // keep-sorted end
}

/// What the peer listener is doing, as the running app set it up. Sent to
/// `ofa remote status`, which cannot tell from the files alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum PeerListener {
    /// Not asked for: remote control or the peer link is off.
    Off,
    /// The peer link is on in the file but waits for the Settings confirm.
    Unconfirmed,
    Serving {
        address: SocketAddr,
    },
    /// Asked for, but its port could not be opened; the phones are served.
    Failed {
        address: SocketAddr,
        reason: BindFailure,
    },
}

/// Why the peer listener's port could not be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BindFailure {
    // keep-sorted start
    Denied,
    InUse,
    Other,
    // keep-sorted end
}

impl From<std::io::ErrorKind> for BindFailure {
    fn from(kind: std::io::ErrorKind) -> Self {
        match kind {
            std::io::ErrorKind::AddrInUse => Self::InUse,
            std::io::ErrorKind::PermissionDenied => Self::Denied,
            _ => Self::Other,
        }
    }
}

impl PeerListener {
    /// Where it serves, if it does.
    pub(crate) fn serving(self) -> Option<SocketAddr> {
        match self {
            Self::Serving { address } => Some(address),
            Self::Off | Self::Unconfirmed | Self::Failed { .. } => None,
        }
    }

    /// Whether binding again could help: only after its port failed.
    pub(crate) fn retryable(self) -> bool {
        matches!(self, Self::Failed { .. })
    }

    /// One line for `ofa remote status`.
    pub(crate) fn describe(self) -> String {
        match self {
            Self::Off => "Peer listener off".to_owned(),
            Self::Unconfirmed => {
                "Peer listener waits for its confirmation in Settings on this computer".to_owned()
            }
            Self::Serving { address } => format!("Peer listener serving on {address}"),
            Self::Failed { address, reason } => {
                let port = address.port();
                match reason {
                    BindFailure::InUse => {
                        format!("Peer listener not serving: port {port} is in use")
                    }
                    BindFailure::Denied => {
                        format!("Peer listener not serving: port {port} is not allowed")
                    }
                    BindFailure::Other => {
                        format!("Peer listener not serving: port {port} could not be opened")
                    }
                }
            }
        }
    }
}

const FILE: &str = "remote-peer.json";
const MAX_FILE: u64 = 1024;

#[derive(Default, Deserialize, Serialize)]
struct Saved {
    confirmed: bool,
}

/// Whether the Settings dialog's confirmation is kept in `state_dir`. A
/// missing or damaged file is no confirmation. Blocks.
pub(crate) fn confirmed(state_dir: &Path) -> bool {
    crate::state_file::read(&state_dir.join(FILE), MAX_FILE)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
        .is_some_and(|saved| saved.confirmed)
}

/// Keeps or clears the confirmation. Blocks.
pub(crate) fn set_confirmed(state_dir: &Path, confirmed: bool) -> super::Result<()> {
    let path = state_dir.join(FILE);
    crate::state_file::write(&path, &Saved { confirmed }).map_err(|error| {
        let source = match error {
            crate::Error::Io(source) => source,
            other => std::io::Error::other(other),
        };
        super::Error::StateWrite { path, source }
    })
}

/// The confirmation as `settings` leave it: a turned-off `peer_link` clears
/// a kept one, so turning it on again needs the dialog again. Blocks.
pub(crate) fn reconcile(settings: &Settings, state_dir: &Path) -> bool {
    let kept = confirmed(state_dir);
    if kept && !settings.peer_link {
        if let Err(error) = set_confirmed(state_dir, false) {
            tracing::warn!(%error, "The peer link's confirmation was not cleared");
        }
        return false;
    }
    let serving = kept && settings.peer_link;
    // The identity a controlling computer pins: made once the link is
    // confirmed, so `ofa remote status` shows it before anyone pairs.
    if serving && let Err(error) = super::peer_identity::ensure(state_dir) {
        tracing::warn!(%error, "The peer link's identity was not made");
    }
    serving
}

/// The peer listener as the app reports it: what the running listeners say,
/// except that a link on in the file but not confirmed says it waits.
pub(crate) fn state(
    settings: &Settings,
    confirmed: bool,
    running: Option<PeerListener>,
) -> PeerListener {
    if settings.enabled && settings.peer_link && !confirmed {
        return PeerListener::Unconfirmed;
    }
    running.unwrap_or(PeerListener::Off)
}

/// Where the peer listener serves, when remote control and `peer_link` are on
/// and the user confirmed it.
pub(crate) fn serving(settings: &Settings, confirmed: bool) -> Option<SocketAddr> {
    (settings.enabled && settings.peer_link && confirmed)
        .then(|| settings.peer_address())
        .flatten()
}

/// The listeners `settings` call for, each with its tag: the phone listener
/// always `Main`, whatever it binds, and the peer listener, `Peer`, once
/// confirmed.
pub(crate) fn listeners(settings: &Settings, confirmed: bool) -> Vec<(SocketAddr, Listener)> {
    if !settings.enabled {
        return Vec::new();
    }
    std::iter::once((settings.address(), Listener::Main))
        .chain(serving(settings, confirmed).map(|address| (address, Listener::Peer)))
        .collect()
}
