//! `remote`: remote control from a phone. `status` says whether it is on and
//! where, answered here from the settings file; `open` opens the app's own
//! remote-control window, where a phone is paired with a code that only that
//! window shows, and removed. Turning it on is a line in `ofa-remote.toml`.
//! `pair-code` asks the app for a code that pairs another computer, printed
//! only to a shell reached over SSH. `peers` lists the computers this one
//! paired with, never their tokens. `peer run NAME -- WORDS` runs `ofa
//! WORDS` on a paired computer, through this computer's app.
use super::{Args, CliError, unknown};
use crate::cli::args::utf8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteCommand {
    /// Whether remote control is on, where it listens, and how many phones.
    Status,
    /// Open the window that pairs and removes phones.
    Open,
    /// A pairing code for a computer, printed only to a shell reached over SSH.
    PairCode,
    /// The computers this one paired with to control, without their tokens.
    Peers,
    /// `ofa WORDS` on the paired computer `peer`, its name or SSH device.
    PeerRun { peer: String, words: Vec<String> },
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
        Some("peer") => peer(args)?,
        _ => return Err(unknown("remote", verb)),
    })
}

fn peer(args: &mut Args) -> Result<RemoteCommand, CliError> {
    match args.verb() {
        Some(verb) if verb == "run" => {}
        Some(verb) => return Err(unknown("remote peer", verb)),
        None => {
            return Err(CliError::MissingArgument {
                command: "remote peer",
                what: "run",
            });
        }
    }
    let peer = args.required_text("a paired computer's name")?;
    let words = args
        .after_separator()
        .ok_or(CliError::MissingArgument {
            command: "remote peer run",
            what: "-- and the command's words",
        })?
        .into_iter()
        .map(utf8)
        .collect::<Result<Vec<_>, _>>()?;
    if words.is_empty() {
        return Err(CliError::MissingArgument {
            command: "remote peer run",
            what: "the command's words after --",
        });
    }
    Ok(RemoteCommand::PeerRun { peer, words })
}
