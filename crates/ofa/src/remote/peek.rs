//! `POST /api/agents/peek`: the last rows of a few listed agents' screens, for
//! the phone's grid. The UI thread only settles where each pane is read
//! ([`super::Backend::peek_targets`]); the reads run here, on the HTTP thread,
//! one after another under one deadline per request, through a cache shared by
//! every phone. A screen is as private as the terminal, so the route stands
//! behind the same gate.
use super::{
    api::{
        Api, Failure, error, failure_response, herdr_pane_id, json_response, optional_host_id,
        route_spec::{PreLogin, RouteSpec},
    },
    http::{Method, Request, Response},
};
use crate::agent_peek::{self, Cache, Key, Peek, Reason};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) const PATH: &str = "/api/agents/peek";
/// A read, so it answers before login; a POST, so approved devices only.
pub(super) const ROUTES: &[RouteSpec] = &[RouteSpec::post(PATH).before_login(PreLogin::Allow)];
pub(super) const MAX_PANES: usize = 12;
/// How long one request may spend reading; panes left over are `deferred`.
pub(super) const DEADLINE: Duration = Duration::from_millis(2_500);
/// How long one read may take, so a daemon that hangs cannot use up the
/// request: a local daemon answers in a couple of milliseconds.
pub(super) const PER_READ: Duration = Duration::from_millis(500);
/// The most bytes of rows one reply carries; previews past it are
/// `deferred`. Each pane's rows are already cut to 2 KiB by the clip, so
/// twelve full panes fit.
pub(super) const MAX_REPLY: usize = 24 * 1024;
/// The longest `known` taken: a `u64` in decimal.
const MAX_KNOWN: usize = 20;

/// A pane a phone asks about, as the UI thread resolves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) host_id: Option<String>,
    pub(super) pane_id: String,
}

/// An entry and the `rev` of the rows the phone already shows.
#[derive(Debug)]
pub(super) struct Asked {
    pub(super) entry: Entry,
    pub(super) known: Option<String>,
}

/// Where a listed agent's screen is read: one boot of one endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) boot_id: String,
    pub(super) endpoint_id: String,
    pub(super) via: Via,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Via {
    /// The daemon's JSON API socket on this computer.
    LocalSocket(PathBuf),
    /// A daemon over SSH or in WSL, whose API socket is not this computer's.
    Remote,
}

/// Why a pane has no preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unavailable {
    /// More than one host lists the pane and the phone named none.
    Ambiguous,
    /// Reading it failed this time.
    Failed,
    /// No host lists it as an agent.
    Gone,
    /// Its daemon's client socket has no known API socket beside it.
    NoSocket,
    RemoteHost,
    /// Its daemon cannot give a preview.
    Unsupported,
}

impl Unavailable {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ambiguous => "ambiguous",
            Self::Failed => "failed",
            Self::Gone => "gone",
            Self::NoSocket => "no_socket",
            Self::RemoteHost => "remote_host",
            Self::Unsupported => "unsupported",
        }
    }
}

impl From<Reason> for Unavailable {
    fn from(reason: Reason) -> Self {
        match reason {
            Reason::Gone => Self::Gone,
            Reason::Unsupported => Self::Unsupported,
            Reason::Unavailable => Self::Failed,
        }
    }
}

/// Where one entry is read, or why it is not.
pub(super) type Resolved = Result<Target, Unavailable>;

pub(super) fn route(api: &Api, request: &Request, now: Instant) -> Option<Response> {
    if request.path != PATH {
        return None;
    }
    if request.method != Method::Post {
        return Some(error(405, "method", "Use POST"));
    }
    if let Err(denied) = api.terminal_gate(request, now) {
        return Some(denied);
    }
    let asked = match parse(request) {
        Ok(asked) => asked,
        Err(refused) => return Some(refused),
    };
    let entries: Vec<Entry> = asked.iter().map(|asked| asked.entry.clone()).collect();
    let resolved = match api.backend().peek_targets(&entries) {
        Ok(resolved) if resolved.len() == entries.len() => resolved,
        Ok(_) => return Some(failure_response(Failure::Unavailable)),
        Err(failure) => return Some(failure_response(failure)),
    };
    // The deadline starts once the window has answered, which takes up to
    // the pump's own bound; it covers the reads only.
    let deadline = Instant::now() + DEADLINE;
    let panes = peek_all(&asked, resolved, api.peeks(), deadline, agent_peek::read);
    Some(json_response(200, &json!({ "panes": panes })))
}

fn parse(request: &Request) -> Result<Vec<Asked>, Response> {
    let bad = || {
        error(
            400,
            "bad_request",
            "Send {\"panes\": [{\"host_id\", \"pane_id\", \"known\"}]} with 1 to 12 panes",
        )
    };
    let body = super::api::parse_body(request).ok_or_else(bad)?;
    let panes = body
        .get("panes")
        .and_then(Value::as_array)
        .filter(|panes| !panes.is_empty() && panes.len() <= MAX_PANES)
        .ok_or_else(bad)?;
    panes
        .iter()
        .map(|pane| {
            let host_id = optional_host_id(pane)?;
            let pane_id = pane
                .get("pane_id")
                .and_then(Value::as_str)
                .filter(|id| herdr_pane_id(id))
                .ok_or_else(bad)?;
            let known = match pane.get("known") {
                None | Some(Value::Null) => None,
                Some(Value::String(known)) if known.len() <= MAX_KNOWN => Some(known.clone()),
                Some(_) => return Err(bad()),
            };
            let entry = Entry {
                host_id,
                pane_id: pane_id.to_owned(),
            };
            Ok(Asked { entry, known })
        })
        .collect()
}

/// What one pane shows in the reply.
enum Shown {
    Deferred,
    Peek(Peek),
    Unavailable(Unavailable),
}

/// Reads each resolved pane in order with `read`, until `deadline`, each read
/// within [`PER_READ`] of its start. A fresh cached preview is shown whatever
/// else holds. Once an endpoint's daemon cannot be reached or does not answer
/// within its read's time, the rest of that endpoint's panes are not tried
/// (`failed`); other endpoints go on. The rows of the reply stay within
/// [`MAX_REPLY`]; a preview past it is `deferred`.
pub(super) fn peek_all(
    asked: &[Asked],
    resolved: Vec<Resolved>,
    cache: &Cache,
    deadline: Instant,
    mut read: impl FnMut(&Path, &str, Instant) -> agent_peek::Result<Peek>,
) -> Vec<Value> {
    let mut stopped: Vec<String> = Vec::new();
    let mut left = MAX_REPLY;
    asked
        .iter()
        .zip(resolved)
        .map(|(asked, resolved)| {
            let pane_id = &asked.entry.pane_id;
            let shown = match resolved {
                Err(why) => Shown::Unavailable(why),
                Ok(Target {
                    via: Via::Remote, ..
                }) => Shown::Unavailable(Unavailable::RemoteHost),
                Ok(Target {
                    boot_id,
                    endpoint_id,
                    via: Via::LocalSocket(socket),
                }) => {
                    let key = Key {
                        boot_id,
                        endpoint_id,
                        pane_id: pane_id.clone(),
                    };
                    let now = Instant::now();
                    if let Some(peek) = cache.get(&key, now) {
                        Shown::Peek(peek)
                    } else if stopped.contains(&key.endpoint_id) {
                        Shown::Unavailable(Unavailable::Failed)
                    } else if now >= deadline {
                        Shown::Deferred
                    } else {
                        let endpoint_id = key.endpoint_id.clone();
                        let within = deadline.min(now + PER_READ);
                        let read = || read(&socket, pane_id, within);
                        match cache.read_through(key, now, read) {
                            Ok(peek) => Shown::Peek(peek),
                            Err(failure) => {
                                let unreachable = matches!(
                                    failure,
                                    agent_peek::Error::Io(_) | agent_peek::Error::Deadline
                                );
                                // Cut off by the request's deadline rather than
                                // its own: the daemon is not known to be slow,
                                // and the rest fall to the deadline below.
                                let late = matches!(failure, agent_peek::Error::Deadline)
                                    && Instant::now() >= deadline;
                                if unreachable && !late {
                                    stopped.push(endpoint_id);
                                }
                                if late {
                                    Shown::Deferred
                                } else {
                                    Shown::Unavailable(failure.reason().into())
                                }
                            }
                        }
                    }
                }
            };
            let shown = match shown {
                Shown::Peek(peek) if !unchanged(asked, &peek) => {
                    let size = peek.rows.iter().map(String::len).sum::<usize>();
                    if size > left {
                        Shown::Deferred
                    } else {
                        left -= size;
                        Shown::Peek(peek)
                    }
                }
                shown => shown,
            };
            pane_value(asked, shown)
        })
        .collect()
}

fn unchanged(asked: &Asked, peek: &Peek) -> bool {
    asked.known.as_deref() == Some(peek.rev.to_string().as_str())
}

/// `rev` is a string: a `u64` loses precision as a JavaScript number.
fn pane_value(asked: &Asked, shown: Shown) -> Value {
    let mut pane = json!({ "pane_id": asked.entry.pane_id });
    if let Some(host_id) = &asked.entry.host_id {
        pane["host_id"] = json!(host_id);
    }
    match shown {
        Shown::Deferred => pane["deferred"] = json!(true),
        Shown::Unavailable(why) => pane["unavailable"] = json!(why.as_str()),
        Shown::Peek(peek) => {
            if unchanged(asked, &peek) {
                pane["unchanged"] = json!(true);
            } else {
                pane["rows"] = json!(peek.rows);
            }
            pane["rev"] = json!(peek.rev.to_string());
        }
    }
    pane
}
