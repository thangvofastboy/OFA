//! Remote control: a phone watches OFA and, if allowed, approves what the
//! autopilot proposes, through a small web app (PWA) OFA serves itself.
//!
//! It is off unless `ofa-remote.toml` (beside `config-gpui.toml`) says
//! `enabled = true`, and it only listens on this machine, a private network
//! address, or a Tailscale address: a public or wildcard `bind` is refused at
//! load. There is no relay and no TLS, so over a plain LAN the traffic is
//! visible to that network; a Tailscale address is already encrypted.
//!
//! A phone pairs with a six-digit code that only the OFA window shows (opened
//! with `ofa remote open`, never printed where an agent could read it), valid
//! for two minutes and five tries, and receives a device token kept hashed on
//! disk. Every request is checked for a permitted `Host` (DNS rebinding), and
//! a state-changing one for a JSON content type and a custom header (CSRF).
//! Failed pairings and tokens lock the door for a minute.
//!
//! - `config`: the settings file and which addresses are allowed.
//! - `devices`: pairing codes, device tokens, and their file.
//! - `http`: a small bounded HTTP/1.1 server, with no new dependency.
//! - `stream`: the live feed the phone keeps open, as server-sent events.
//! - `api`: routes, authentication, and the [`Backend`] they call.
//! - `cleanup`: what a phone reads of the computer's Clean up and asks of it.
//! - `assets`: the web app, embedded.
//! - `pump`: the UI-thread side that answers the backend's calls.
//! - `panel`: the window that shows the address and the pairing code.
//! - `watchdog`: restarts a listener that silently stopped answering.

mod answered;
mod api;
mod assets;
mod boot_wait;
pub(crate) mod chat;
mod cleanup;
mod cleanup_auto;
mod cleanup_junk;
mod config;
mod confirm_ticket;
mod confirmed;
mod desk;
mod devices;
mod devloop;
mod display_text;
mod files;
#[cfg(target_os = "linux")]
mod headless;
mod health;
mod http;
mod last_reply;
mod lockout;
mod network;
pub(crate) mod notices;
mod pane_attach;
mod panel;
mod peek;
pub(crate) mod peer;
mod peer_consent;
mod peer_identity;
mod phone_profiles;
mod pr;
#[cfg(target_os = "linux")]
mod prelogin_history;
mod processes;
mod pump;
mod qr;
mod remote_confirm_consent;
mod report;
mod screen;
mod share;
mod stream;
mod tab_rename;
mod tailscale_line;
mod tasks;
mod terminal;
mod wake;
mod watchdog;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use api::{ClaudeAnswer, ClaudeCall, ClaudeFailure, ClaudePane, Failure as ApiFailure};
pub(crate) use config::{PhoneCleanup, Settings, permitted};
pub(crate) use desk::claude_step;

/// Whether `ofa run NAME` names a command a phone may run, by the same table.
pub(crate) fn desk_allows(name: &str) -> bool {
    desk::command(name).is_some()
}
pub(crate) use devices::{Device, Kind, Origin, Store};
#[cfg(target_os = "linux")]
pub(crate) use headless::{Login, LoginState};
#[cfg(test)]
pub(crate) use http::Listener;
pub(crate) use network::{Addresses, Reach, reach_of};
pub(crate) use pane_attach::{pane_get, pane_process_config, pane_processes};
pub(crate) use panel::open as open_panel;
pub(crate) use peer_consent::{BindFailure, PeerListener};
#[cfg(target_os = "linux")]
pub(crate) use prelogin_history::{line as prelogin_line, summary as prelogin_summary};
pub(crate) use pump::{
    Remote, apply, confirm_peer_link, confirm_remote_confirm, install, retry_peer, settings_path,
};
pub(crate) use report::Report;
pub(crate) use screen::crop;

#[cfg(test)]
use assets::has as assets_has;

use std::{net::SocketAddr, path::PathBuf};

/// Why remote control could not start or serve.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("{host:?} is not a host name remote control accepts")]
    BadHost { host: String },
    #[error("terminal_secret must be 16 to 128 visible ASCII characters")]
    BadSecret,
    #[error("Cannot listen on {addr} for remote control")]
    Bind {
        addr: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Cleanup(#[from] cleanup::Error),
    #[error("Cannot edit {}", path.display())]
    ConfigEdit {
        path: PathBuf,
        #[source]
        source: toml_edit::TomlError,
    },
    #[error("{} is not valid remote-control settings", path.display())]
    ConfigParse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("Cannot read {}", path.display())]
    ConfigRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Remote control may listen on at most {limit} devices")]
    DeviceLimit { limit: usize },
    #[error(transparent)]
    File(#[from] files::FileError),
    #[error(transparent)]
    LastReply(#[from] last_reply::Error),
    #[error("Remote control needs a state directory")]
    NoStateDirectory,
    #[error("The pairing code is wrong or expired")]
    NotPaired,
    #[error(transparent)]
    Peer(#[from] peer_consent::PeerError),
    #[error(transparent)]
    PeerLink(#[from] peer::Error),
    #[error(transparent)]
    Pr(#[from] pr::Error),
    #[error(
        "Remote control binds {addr}, which is a public or wildcard address; use this machine, a private network, or Tailscale"
    )]
    PublicBind { addr: std::net::IpAddr },
    #[error("Cannot get random bytes for a pairing")]
    Random(#[source] getrandom::Error),
    #[error(transparent)]
    Share(#[from] share::ShareError),
    #[error(transparent)]
    Startup(#[from] crate::startup::Error),
    #[error("Cannot save {}", path.display())]
    StateWrite {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Tasks(#[from] tasks::Error),
    #[error("Port 0 is not a port")]
    ZeroPort,
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;

// Settings saves the file through the root error; the concrete source stays
// in the chain, as `herdr_settings` does.
impl From<Error> for crate::Error {
    fn from(source: Error) -> Self {
        Self::ConfigFile {
            uri: None,
            source: Box::new(source),
        }
    }
}
