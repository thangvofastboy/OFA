//! The local Tailscale client, asked through its own CLI
//! (`tailscale status --json`). Only the local daemon is asked; peers are never
//! contacted. Device discovery lists peers from it, and remote control tells
//! the user why a phone cannot reach this machine over it.
use crate::{Error, Result};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    net::IpAddr,
    path::{Path, PathBuf},
    time::Duration,
};

/// The status call is local IPC to `tailscaled`.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(5);
/// A large tailnet's status stays well under this.
pub(crate) const OUTPUT_LIMIT: u64 = 4 * 1024 * 1024;
/// A sign-in link longer than this is not one Tailscale hands out.
const MAX_SIGN_IN_URL: usize = 2048;

/// Where the CLI lives when a GUI app's `PATH` does not reach it: Homebrew on
/// Apple silicon and Intel, the Mac app bundle, and Linux packages.
const LOCATIONS: [&str; 4] = [
    "/opt/homebrew/bin/tailscale",
    "/usr/local/bin/tailscale",
    "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
    "/usr/bin/tailscale",
];

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Status {
    /// `Running` once connected; `Stopped`, `NeedsLogin`, and others leave
    /// peers listed from before, which cannot be reached.
    #[serde(default)]
    pub(crate) backend_state: Option<String>,
    #[serde(default)]
    pub(crate) peer: Option<BTreeMap<String, Peer>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Peer {
    #[serde(default, rename = "DNSName")]
    pub(crate) dns_name: String,
    #[serde(default)]
    pub(crate) host_name: String,
    #[serde(default, rename = "OS")]
    pub(crate) os: String,
    #[serde(default)]
    pub(crate) online: bool,
    #[serde(default, rename = "TailscaleIPs")]
    pub(crate) addresses: Vec<IpAddr>,
}

/// The two fields the status line needs. Read on their own so a peer entry
/// this client does not expect cannot turn a running Tailscale into an
/// unreadable one.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Backend {
    #[serde(default)]
    backend_state: Option<String>,
    /// The page that finishes a sign-in in progress, while `NeedsLogin`.
    #[serde(default, rename = "AuthURL")]
    auth_url: Option<String>,
}

/// The first `tailscale` on `PATH`, then the usual install locations.
pub(crate) fn executable(path: &OsStr, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|directory| directory.join("tailscale"))
        .chain(LOCATIONS.into_iter().map(PathBuf::from))
        .find(|candidate| candidate.is_absolute() && exists(candidate))
}

pub(crate) fn parse(json: &[u8]) -> Result<Status> {
    serde_json::from_slice(json).map_err(Error::TailscaleJson)
}

/// Where the local Tailscale stands, as far as a phone reaching this machine
/// over it is concerned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum State {
    NotInstalled,
    /// The CLI failed without a status document: its daemon is not running or
    /// cannot be reached.
    NotRunning,
    /// Not asked (Windows), not answered in time, cut short, or naming a state
    /// not known here.
    Unknown,
    /// Switched off (`Stopped`).
    Off,
    /// `NeedsLogin`; `sign_in` is the page that finishes it, when the daemon
    /// gave one on Tailscale's own sign-in host.
    SignedOut {
        sign_in: Option<String>,
    },
    /// `NeedsMachineAuth`: an admin must approve this machine.
    AwaitingApproval,
    Starting,
    Running,
}

/// What the CLI printed and how it ended, as [`state_from`] reads it.
struct Answer<'a> {
    stdout: &'a [u8],
    succeeded: bool,
    truncated: bool,
}

/// Asks the local CLI. Blocks up to its timeout: call it from the background
/// executor. On Windows it is not asked: finding and running its console CLI
/// there is unproven, so the line says the status could not be read.
pub(crate) fn state() -> State {
    if cfg!(windows) {
        return State::Unknown;
    }
    let path = crate::login_env::path().unwrap_or_default();
    let Some(executable) = executable(&path, |path| path.is_file()) else {
        return State::NotInstalled;
    };
    match crate::process::run_bounded(
        &executable,
        ["status", "--json"],
        std::iter::empty::<(&str, &str)>(),
        "",
        TIMEOUT,
        OUTPUT_LIMIT as usize,
    ) {
        Ok(output) => state_from(Answer {
            stdout: &output.stdout,
            succeeded: output.status.success(),
            truncated: output.truncated,
        }),
        Err(error) => {
            tracing::info!(category = "remote", %error, "Tailscale status unreadable");
            State::Unknown
        }
    }
}

/// The state an answer describes. The output is read whatever the exit
/// status, since a stopped or signed-out daemon may still print it; only a
/// failure with no status document means the daemon is not running.
fn state_from(answer: Answer) -> State {
    if answer.truncated {
        return State::Unknown;
    }
    let Ok(backend) = serde_json::from_slice::<Backend>(answer.stdout) else {
        return if answer.succeeded {
            State::Unknown
        } else {
            State::NotRunning
        };
    };
    match backend.backend_state.as_deref() {
        Some("Running") => State::Running,
        Some("Stopped") => State::Off,
        Some("NeedsLogin") => State::SignedOut {
            sign_in: backend.auth_url.as_deref().and_then(sign_in_page),
        },
        Some("NeedsMachineAuth") => State::AwaitingApproval,
        Some("Starting") => State::Starting,
        _ => State::Unknown,
    }
}

/// `raw` when it is an `https` page on `login.tailscale.com` with no user,
/// password, or port: the daemon's text is not trusted to name any other site.
pub(crate) fn sign_in_page(raw: &str) -> Option<String> {
    if raw.len() > MAX_SIGN_IN_URL {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.host_str() == Some("login.tailscale.com"))
    .then(|| url.to_string())
}

#[cfg(test)]
mod tests;
