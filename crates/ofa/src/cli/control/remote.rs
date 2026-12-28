//! `remote`: remote control from a phone. `status` says whether it is on and
//! where, answered here from the settings file; `open` opens the app's own
//! remote-control window, where a phone is paired with a code that only that
//! window shows, and removed. Turning it on is a line in `ofa-remote.toml`.
//! `pair-code` asks the app for a code that pairs another computer, printed
//! only to a shell reached over SSH. `peers` lists the computers this one
//! paired with, never their tokens.
use super::{Args, CliError, unknown};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteCommand {
    /// Whether remote control is on, where it listens, and how many phones.
    Status,
    /// Open the window that pairs and removes phones.
    Open,
    /// A pairing code for a computer, printed only to a shell reached over SSH.
    PairCode,
    /// The computers this one paired with to control, without their tokens.
    Peers,
}

pub(super) fn remote(args: &mut Args) -> Result<RemoteCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(RemoteCommand::Status);
    };
    Ok(match verb.to_str() {
        Some("status") => RemoteCommand::Status,
        Some("open") => RemoteCommand::Open,
        Some("pair-code") => RemoteCommand::PairCode,
        Some("peers") => RemoteCommand::Peers,
        _ => return Err(unknown("remote", verb)),
    })
}
