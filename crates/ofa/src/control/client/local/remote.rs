//! `remote`: `status` is answered here from the settings file and the paired
//! phones' file, whether or not OFA runs, and asks a running OFA whether its
//! peer listener serves; `open` asks the running app for its remote-control
//! window. Neither prints a pairing code or a token.
//! `pair-code` asks the app for a computer's pairing code, which only a shell
//! reached over SSH is issued and which this answer alone carries.
use super::Output;
use crate::{
    cli::control::RemoteCommand,
    control::{
        client::{Context, unexpected},
        protocol::{
            Request, Response,
            settings::{PairCode, Reply, SettingsOp},
            work::WorkOp,
        },
    },
    remote::{PeerListener, Report},
};
use serde_json::json;
use std::{ffi::OsStr, net::IpAddr};

pub(in crate::control::client) fn remote(
    command: RemoteCommand,
    context: &Context,
) -> crate::Result<Output> {
    match command {
        RemoteCommand::Status => {
            let mut report = Report::read();
            report.peer_listener =
                peer_listener_of(context.call(Request::Settings, SettingsOp::RemoteState));
            Ok(Output::data(report.describe(), &report)?)
        }
        RemoteCommand::Open => context.act(Request::Work, WorkOp::RemoteOpen),
        RemoteCommand::PairCode => match context.call(
            Request::Settings,
            SettingsOp::PairCode {
                ssh_client: reported_client(std::env::var_os("SSH_CONNECTION").as_deref()),
            },
        )? {
            Response::Settings {
                reply: Reply::PairCode { code },
            } => pair_code(&code),
            response => Err(unexpected(response)),
        },
    }
}

/// The code as text and as `--json` data `{code, expires_in}`.
pub(in crate::control::client) fn pair_code(code: &PairCode) -> crate::Result<Output> {
    Output::data(
        format!(
            "Pairing code: {}\nIt works once, within {} seconds, for the computer you pair over this SSH connection. That computer starts unapproved: approve it in OFA's Settings on this computer.",
            code.digits, code.expires_in
        ),
        &json!({ "code": code.digits, "expires_in": code.expires_in }),
    )
}

/// The running app's peer listener, from its answer; none when OFA does not
/// run or answers otherwise, as the files alone are then all there is.
pub(in crate::control::client) fn peer_listener_of(
    answer: crate::Result<Response>,
) -> Option<PeerListener> {
    match answer {
        Ok(Response::Settings {
            reply: Reply::RemoteState { peer },
        }) => Some(peer),
        _ => None,
    }
}

/// The client address in `SSH_CONNECTION` ("client port server port"),
/// parsed as an address; anything else is dropped rather than sent.
pub(in crate::control::client) fn reported_client(value: Option<&OsStr>) -> Option<IpAddr> {
    value?.to_str()?.split_whitespace().next()?.parse().ok()
}
