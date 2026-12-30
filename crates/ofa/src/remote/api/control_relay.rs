//! `POST /api/control`: a paired phone or computer runs an `ofa` command
//! here. The words are parsed by the real command line parser, classified
//! (`control::classify`), and only reads, easily undone actions and, behind
//! the terminal gate, terminal commands run, with a context that has no pane,
//! workspace or folder of this app, but the open checkout a `--repo` names.
//! The answer is the command's `--json` output.
use super::{Api, error, json_response};
use crate::{
    cli::{LaunchMode, LaunchOptions, control::ControlCommand},
    control::{Class, Context, Reason, classify, repo_of},
    remote::{
        devices::Device,
        http::{Request, Response},
    },
};
use serde::Deserialize;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

/// The most words one command may have.
pub(in crate::remote) const MAX_WORDS: usize = 64;
/// The largest body, in bytes.
pub(in crate::remote) const MAX_BODY: usize = 4096;
/// The largest answer, in bytes of JSON.
pub(in crate::remote) const MAX_OUTPUT: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    args: Vec<String>,
    /// The ticket a `confirm_required` answer gave, to run what it names.
    #[serde(default)]
    ticket: Option<String>,
}

impl Api {
    pub(super) fn control(&self, request: &Request, device: &Device, now: Instant) -> Response {
        if request.body.len() > MAX_BODY {
            return error(413, "too_large", "Send at most 4 KiB");
        }
        let Ok(body) = serde_json::from_slice::<Body>(&request.body) else {
            return error(400, "bad_request", "Send {\"args\": [\"word\", ...]}");
        };
        if body.args.is_empty() || body.args.len() > MAX_WORDS {
            return error(400, "bad_request", "Send 1 to 64 words");
        }
        let command = match parse(&body.args) {
            Ok(command) => command,
            Err(message) => return error(400, "bad_command", &message),
        };
        let class = classify(&command);
        if body.ticket.is_some() && !matches!(class, Class::RemoteConfirm(_)) {
            return error(
                400,
                "bad_request",
                "Only a command confirmed on the device takes a ticket",
            );
        }
        match class {
            Class::Read | Class::Act => {}
            Class::Terminal => {
                if let Err(refused) = self.terminal_gate(request, now) {
                    return refused;
                }
            }
            Class::RemoteConfirm(action) => {
                return self.remote_confirm(
                    request,
                    device,
                    action,
                    &format!("{command:?}"),
                    body.ticket.as_deref(),
                    now,
                );
            }
            Class::ComputerConfirm => {
                if self.waiting_for_login() {
                    return super::waiting_for_login();
                }
                return error(
                    403,
                    "confirm_on_computer",
                    "Confirm this in the app on the computer",
                );
            }
            Class::Refused(reason) => return refused(reason),
        }
        let base_dir = match repo_of(&command) {
            None => None,
            Some(repo) => match self.backend.open_folders() {
                Ok(open) => match open_checkout(repo, &open, home().as_deref()) {
                    Some(root) => Some(root),
                    None => {
                        return error(
                            403,
                            "not_open_checkout",
                            "--repo must name a checkout open in a pane of this computer",
                        );
                    }
                },
                Err(failure) => return super::failure_response(failure),
            },
        };
        let context = Context::for_relay(base_dir);
        match self
            .backend
            .control(command, &context, &device_name(device))
        {
            Ok(output) => answer(output.parts().1),
            Err(crate::Error::ControlRejected { code, message }) => json_response(
                422,
                &json!({
                    "error": "rejected",
                    "code": code,
                    "message": message,
                }),
            ),
            Err(failed) => {
                tracing::warn!(error = %failed, "A relayed command failed");
                error(500, "failed", &failed.to_string())
            }
        }
    }
}

/// The words as `ofa WORDS` would parse them, only as a command of the app.
fn parse(args: &[String]) -> Result<ControlCommand, String> {
    match LaunchOptions::parse(args) {
        Ok(LaunchOptions {
            mode: LaunchMode::Control(invocation),
            ..
        }) => Ok(invocation.command),
        Ok(_) => Err("Not a command of the app".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

fn refused(reason: Reason) -> Response {
    let message = match reason {
        Reason::UseTypedRoute => "This has its own call with a confirm",
        Reason::NeedsRepo => "Name a checkout open on the computer with --repo",
        _ => "This command is not run for a paired device",
    };
    error(403, reason.code(), message)
}

/// `repo`'s checkout, when it is the Git top-level of a folder a pane of this
/// computer is in. A parent repository holding that checkout does not count,
/// nor does `home` or a folder above it, so a home kept in Git is never
/// opened to a device by a pane in a plain folder under it.
pub(in crate::remote) fn open_checkout(
    repo: &Path,
    open: &[PathBuf],
    home: Option<&Path>,
) -> Option<PathBuf> {
    if !repo.is_absolute() {
        return None;
    }
    let root = repo.canonicalize().ok()?;
    open.iter()
        .filter_map(|folder| folder.canonicalize().ok())
        .any(|folder| git_top(&folder, home).as_deref() == Some(root.as_path()))
        .then_some(root)
}

/// The nearest folder at or above `folder` holding `.git`, below `home`.
fn git_top(folder: &Path, home: Option<&Path>) -> Option<PathBuf> {
    for dir in folder.ancestors() {
        if home.is_some_and(|home| home.starts_with(dir)) {
            return None;
        }
        if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
            return Some(dir.to_path_buf());
        }
    }
    None
}

/// The canonical home folder, when there is one.
fn home() -> Option<PathBuf> {
    crate::config::home().ok()?.canonicalize().ok()
}

/// The device's name as the app shows who relayed: printable, at most
/// `MAX_CLIENT_NAME` bytes.
fn device_name(device: &Device) -> String {
    let mut name = String::new();
    let printable = crate::remote::display_text::printable(&device.name, usize::MAX);
    for character in printable.trim().chars() {
        if name.len() + character.len_utf8() > crate::control::MAX_CLIENT_NAME {
            break;
        }
        name.push(character);
    }
    if name.is_empty() {
        name.push_str("A paired device");
    }
    name
}

fn answer(json: &serde_json::Value) -> Response {
    let response = json_response(200, json);
    if response.body.len() > MAX_OUTPUT {
        return error(
            502,
            "output_too_large",
            "The answer is larger than 256 KiB; narrow the command",
        );
    }
    response
}
