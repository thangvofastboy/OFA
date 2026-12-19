//! The drawer's reads, run on the background executor: Herdr's record of
//! the pane, then the session through `claude_session::gather`, or only the
//! transcript's tail and activity while Herdr still names the same session.
use crate::claude_session::{
    self, Error,
    activity::{self, Activity},
    context::{self, Tail},
    environ,
    gather::{self, Gathered, Pane},
    launches,
    locate::Located,
    memory,
};
use std::path::PathBuf;

/// The pane a read is for, as the snapshot names it: a read for another
/// pane or folder than the drawer shows by then is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) cwd: Option<String>,
    pub(crate) pane_id: String,
}

/// Why the pane shows no session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoSession {
    /// The window has no focused pane.
    NoPane,
    NotClaude,
    NoTranscript,
    /// The transcript was found and could not be read.
    Unreadable,
}

impl From<&Error> for NoSession {
    fn from(error: &Error) -> Self {
        match error {
            Error::NotClaude => Self::NotClaude,
            Error::BadId | Error::NoTranscript | Error::Outside => Self::NoTranscript,
            _ => Self::Unreadable,
        }
    }
}

/// What a read finds out from scratch.
#[derive(Debug)]
pub(crate) struct Resolved {
    pub(crate) chat: Vec<crate::remote::chat::ChatEntry>,
    /// The checkout the pane is in.
    pub(crate) repo: Option<PathBuf>,
    pub(crate) session: Result<Box<Gathered>, NoSession>,
}

#[derive(Debug)]
pub(crate) enum Found {
    Resolved(Box<Resolved>),
    /// The end of the session shown, read again; `None` when it could not be.
    Tail {
        activity: Option<Activity>,
        chat: Vec<crate::remote::chat::ChatEntry>,
        tail: Option<Tail>,
        transcript: PathBuf,
    },
}

/// One read's result, with the pane it was for.
#[derive(Debug)]
pub(crate) struct Read {
    pub(crate) found: Found,
    /// The serial of the ask it answers.
    pub(crate) serial: u64,
    pub(crate) target: Target,
}

pub(super) enum AskKind {
    Resolve,
    /// Only the tail of `located`, while Herdr still names `session`.
    Tail {
        located: Located,
        session: Option<String>,
    },
}

/// What the UI thread hands the background read.
pub(super) struct Ask {
    /// The boot of the daemon the snapshot came from, which a launch
    /// record must have been made under.
    pub(super) boot_id: Option<String>,
    pub(super) home: PathBuf,
    pub(super) kind: AskKind,
    /// Which read this is, handed back with its answer.
    pub(super) serial: u64,
    /// The daemon's client socket, which Herdr's API socket sits beside.
    pub(super) socket: PathBuf,
    pub(super) target: Target,
}

/// What the pane's `claude` processes say of their config folder: only
/// Linux shows another process's environment.
#[cfg(target_os = "linux")]
fn process_config(socket: &std::path::Path, pane_id: &str) -> Option<environ::ProcessConfig> {
    let processes = crate::remote::pane_processes(socket, pane_id).ok()?;
    gather::process_config(&processes, environ::read)
}

#[cfg(not(target_os = "linux"))]
fn process_config(_: &std::path::Path, _: &str) -> Option<environ::ProcessConfig> {
    None
}

/// Runs `ask`. Blocks on Herdr's API and the session's files.
pub(super) fn run(ask: Ask) -> Read {
    let Ask {
        boot_id,
        home,
        kind,
        serial,
        socket,
        target,
    } = ask;
    let info = crate::remote::pane_get(&socket, &target.pane_id).ok();
    let named = info.as_ref().and_then(gather::session_key);
    let roots = claude_session::allowed_roots(crate::cost::claude_roots(), &home);
    let recent_chat = |pane: Option<&serde_json::Value>| -> Vec<crate::remote::chat::ChatEntry> {
        let Some(pane) = pane else {
            return Vec::new();
        };
        let Ok(feed) = crate::remote::chat::read_pane(pane, &roots, &home) else {
            return Vec::new();
        };
        let skip = feed.messages.len().saturating_sub(12);
        feed.messages.into_iter().skip(skip).collect()
    };
    if let AskKind::Tail { located, session } = &kind
        && named == *session
    {
        return Read {
            found: Found::Tail {
                activity: activity::read(located).ok(),
                chat: recent_chat(info.as_ref()),
                tail: context::read_tail(located).ok(),
                transcript: located.transcript.clone(),
            },
            serial,
            target,
        };
    }
    let chat = recent_chat(info.as_ref());
    // Herdr reuses pane ids: the record counts only for the same terminal.
    let launch = info
        .as_ref()
        .and_then(|info| info["terminal_id"].as_str())
        .zip(boot_id.as_deref())
        .and_then(|(terminal, boot)| {
            launches::config_dir(&socket, &target.pane_id, terminal, boot)
        });
    let pane = Pane {
        cwd: target.cwd.as_deref(),
        info: info.as_ref(),
        launch: launch.as_deref(),
    };
    let session = gather::gather(&home, &roots, pane, || {
        process_config(&socket, &target.pane_id)
    });
    let repo = match &session {
        Ok(gathered) => gathered.repo.clone(),
        Err(_) => target
            .cwd
            .as_deref()
            .and_then(|cwd| memory::repo_root(std::path::Path::new(cwd))),
    };
    Read {
        found: Found::Resolved(Box::new(Resolved {
            chat,
            repo,
            session: session
                .map(Box::new)
                .map_err(|error| NoSession::from(&error)),
        })),
        serial,
        target,
    }
}
