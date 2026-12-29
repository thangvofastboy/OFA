//! `remote`: `status` is answered here from the settings file and the paired
//! phones' file, whether or not OFA runs, and asks a running OFA whether its
//! peer listener serves; `open` asks the running app for its remote-control
//! window. Neither prints a pairing code or a token.
//! `pair-code` asks the app for a computer's pairing code, which only a shell
//! reached over SSH is issued and which this answer alone carries.
//! `peers` reads `peers.json` here and prints everything but the tokens.
//! `peer run` asks the app, which holds the link, to run words on a peer.
use super::Output;
use crate::{
    cli::control::RemoteCommand,
    control::{
        client::{Context, unexpected},
        protocol::{
            ErrorCode, Request, Response,
            settings::{PairCode, Reply, SettingsOp},
            work::WorkOp,
        },
    },
    remote::{
        PeerListener, Report,
        peer::store::{self, Listed},
    },
};
use serde_json::json;
use std::{ffi::OsStr, net::IpAddr, path::Path};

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
        RemoteCommand::Peers => peers(crate::preferences::state_dir().as_deref()),
        RemoteCommand::PeerRun { peer, words } => {
            match context.call(Request::Settings, SettingsOp::PeerRun { peer, words })? {
                Response::Settings {
                    reply:
                        Reply::PeerRun {
                            answer,
                            host,
                            status,
                        },
                } => peer_answer(&host, status, answer),
                response => Err(unexpected(response)),
            }
        }
    }
}

/// The peer's answer: on success its command's `--json` output, printed as
/// JSON either way; otherwise why it refused, as an error of this command.
pub(in crate::control::client) fn peer_answer(
    host: &str,
    status: u16,
    answer: serde_json::Value,
) -> crate::Result<Output> {
    if (200..300).contains(&status) {
        let text = serde_json::to_string_pretty(&answer)?;
        return Output::data(text, &answer);
    }
    // The other computer wants a confirm, which this computer's window asks.
    if status == 428
        && answer.get("confirm").and_then(serde_json::Value::as_str) == Some("in_window")
    {
        let asked = answer
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        return Output::data(
            format!("{host} wants a confirm. Confirm it in OFA's window on this computer: {asked}"),
            &answer,
        );
    }
    let field = |name: &str| answer.get(name).and_then(serde_json::Value::as_str);
    let reason = field("error").unwrap_or("refused");
    let message = field("message").unwrap_or("The other computer refused the command");
    let code = match status {
        400 | 413 => ErrorCode::InvalidRequest,
        403 => ErrorCode::Unsupported,
        422 => answer
            .get("code")
            .cloned()
            .and_then(|code| serde_json::from_value(code).ok())
            .unwrap_or(ErrorCode::Failed),
        503 => ErrorCode::Busy,
        _ => ErrorCode::Failed,
    };
    Err(crate::Error::ControlRejected {
        code,
        message: format!("{host}: {message} ({reason})"),
    })
}

/// The paired computers in `state_dir`, as text and as `--json` data
/// `{peers: [{host, name, paired, paired_with, peer_port}]}`. Blocks.
pub(in crate::control::client) fn peers(state_dir: Option<&Path>) -> crate::Result<Output> {
    let peers = match state_dir {
        Some(dir) => store::load(dir).map_err(crate::remote::Error::from)?,
        None => Vec::new(),
    };
    let listed: Vec<Listed> = peers.iter().map(Listed::from).collect();
    Output::data(describe_peers(&listed), &json!({ "peers": listed }))
}

/// One line per paired computer: name, SSH device and when it paired.
fn describe_peers(peers: &[Listed]) -> String {
    if peers.is_empty() {
        return "No computers are paired to be controlled from here.".to_owned();
    }
    peers
        .iter()
        .map(|peer| {
            let paired = store::paired_date(peer.paired);
            format!("{}\tvia {}\tpaired {paired}", peer.name, peer.host)
        })
        .collect::<Vec<_>>()
        .join("\n")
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
