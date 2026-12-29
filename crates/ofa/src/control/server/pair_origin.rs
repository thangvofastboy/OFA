//! Where an `ofa remote pair-code` call came from: only a shell reached
//! over SSH may be issued a code. The process that connected, recorded at
//! accept, must descend from an `sshd` or `sshd-session` owned by root, and
//! neither from the Herdr server nor from this app. Approval of the device
//! it pairs is the boundary; this check is defence in depth, which `ssh
//! localhost ofa remote pair-code` from a pane passes.
use super::{main_windows, socket};
use crate::{
    control::protocol::{
        Caller, ErrorCode, Response,
        relay::Via,
        settings::{PairCode, Reply},
    },
    i18n::tr,
    remote::Store,
    window::Flash,
};
use gpui::App;
use socket::Connected;
use std::{net::IpAddr, os::fd::OwnedFd, time::Instant};

/// Ancestors looked at before giving up; a real chain is a handful deep.
const MAX_DEPTH: usize = 64;
/// The Herdr server's process name: a pane's shell descends from it.
const HERDR: &str = "herdr";
/// Start times are whole seconds, rounded apart from the accept time: a
/// process may read as started this long after it connected.
const START_SLACK: u64 = 1;

/// One process as the table shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Process {
    pub(super) name: String,
    pub(super) parent: Option<u32>,
    /// Unix seconds when it started.
    pub(super) started: u64,
    pub(super) uid: Option<u32>,
}

/// Why no code is issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum Refusal {
    // keep-sorted start
    #[error("An MCP client cannot be issued a pairing code")]
    Mcp,
    #[error("The process that asked could not be identified")]
    NoCaller,
    #[error("Run it in a shell reached over SSH; this one does not descend from the SSH server")]
    NoSsh,
    #[error(
        "The peer link is not serving: turn on \"Let another computer control this one\" in OFA's Settings on this computer, or free its port"
    )]
    NotServing,
    #[error("Run it over SSH, not in a Herdr pane")]
    Pane,
    #[error("The process that asked is not the one that connected")]
    Replaced,
    #[error("OFA itself cannot be issued a pairing code")]
    ThisApp,
    #[error("remote pair-code works only on Linux")]
    Unsupported,
    // keep-sorted end
}

impl Refusal {
    /// The error code it answers with.
    pub(super) fn code(self) -> ErrorCode {
        match self {
            Self::NotServing | Self::Unsupported => ErrorCode::Unsupported,
            Self::Mcp
            | Self::NoCaller
            | Self::NoSsh
            | Self::Pane
            | Self::Replaced
            | Self::ThisApp => ErrorCode::InvalidRequest,
        }
    }
}

/// Refuses before anything is read: a relayed request, another system, a
/// peer link that does not serve, or a caller the kernel did not name.
pub(super) fn precheck(
    via: Option<&Via>,
    serving: bool,
    connected: Option<Connected>,
) -> Result<Connected, Refusal> {
    // A relayed request never issues a code, whoever relays it.
    if via.is_some() {
        return Err(Refusal::Mcp);
    }
    if !cfg!(target_os = "linux") {
        return Err(Refusal::Unsupported);
    }
    if !serving {
        return Err(Refusal::NotServing);
    }
    connected.ok_or(Refusal::NoCaller)
}

/// Judges the chain of the caller's ancestors in `table`; `app` is this
/// app's pid. The caller itself must be the process that connected: owned by
/// the uid the kernel recorded and started before the connection.
pub(super) fn judge(
    caller: Connected,
    app: u32,
    table: impl Fn(u32) -> Option<Process>,
) -> Result<(), Refusal> {
    let first = table(caller.pid).ok_or(Refusal::NoSsh)?;
    // The start time is boot time plus the kernel's uptime count, and the
    // accept time is the wall clock: a clock step or a suspend between them
    // can make a genuine caller look started later and refuse it as
    // replaced. That fails safe; the user runs it again.
    if first.uid != Some(caller.uid) || first.started > caller.accepted + START_SLACK {
        return Err(Refusal::Replaced);
    }
    let mut ssh = false;
    let mut next = Some(caller.pid);
    for _ in 0..MAX_DEPTH {
        let Some(current) = next else {
            return if ssh { Ok(()) } else { Err(Refusal::NoSsh) };
        };
        if current == app {
            return Err(Refusal::ThisApp);
        }
        let Some(process) = table(current) else {
            return Err(Refusal::NoSsh);
        };
        if process.name == HERDR {
            return Err(Refusal::Pane);
        }
        // Owned by root: a process the user started and named sshd proves
        // nothing.
        ssh |= matches!(process.name.as_str(), "sshd" | "sshd-session") && process.uid == Some(0);
        next = process.parent.filter(|parent| *parent != current);
    }
    // Deeper than any real chain, or a loop: refused rather than guessed.
    Err(Refusal::NoSsh)
}

/// The pid a pidfd's `fdinfo` names: -1 once that process has ended.
pub(super) fn fdinfo_pid(fdinfo: &str) -> Option<i64> {
    fdinfo
        .lines()
        .find_map(|line| line.strip_prefix("Pid:"))
        .and_then(|pid| pid.trim().parse().ok())
}

/// Whether `pidfd` still names a live `pid`. Read after the process table,
/// so the table it was judged by described that process. Blocks.
pub(super) fn still_same(pidfd: &OwnedFd, pid: u32) -> bool {
    use std::os::fd::AsRawFd;
    std::fs::read_to_string(format!("/proc/self/fdinfo/{}", pidfd.as_raw_fd()))
        .ok()
        .as_deref()
        .and_then(fdinfo_pid)
        == Some(i64::from(pid))
}

/// The machine's processes, read once, off the UI thread. Blocks.
#[cfg(target_os = "linux")]
fn processes() -> impl Fn(u32) -> Option<Process> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    // Without a table every lookup misses, which refuses the code.
    let system = System::new().ok().map(|mut system| {
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_user(UpdateKind::Always),
        );
        system
    });
    move |pid| {
        system
            .as_ref()?
            .process(Pid::from_u32(pid))
            .map(|process| Process {
                name: process.name().to_string_lossy().into_owned(),
                parent: process.parent().map(Pid::as_u32),
                started: process.start_time(),
                uid: process.user_id().map(|uid| **uid),
            })
    }
}

/// Judges the caller against a fresh table, then checks its pidfd, when
/// the kernel gave one, still names it. Blocks.
fn judge_now(caller: Connected, app: u32, pidfd: Option<OwnedFd>) -> Result<(), Refusal> {
    #[cfg(target_os = "linux")]
    let table = processes();
    #[cfg(not(target_os = "linux"))]
    let table = |_| None;
    judge(caller, app, table)?;
    match pidfd {
        Some(pidfd) if !still_same(&pidfd, caller.pid) => Err(Refusal::Replaced),
        _ => Ok(()),
    }
}

/// Whether the peer listener serves, which an SSH code needs to be any use.
fn peer_serving(cx: &App) -> bool {
    cx.try_global::<crate::remote::Remote>()
        .is_some_and(|remote| {
            remote.peer_confirmed
                && remote
                    .running
                    .as_ref()
                    .is_some_and(|running| running.peer.serving().is_some())
        })
}

/// Answers `remote pair-code`: refused unless the caller is a shell reached
/// over SSH and the peer link serves. The ancestry is read on the background
/// executor; the code is made and answered on the UI thread, and appears
/// only in the answer, never in a log or the toast.
pub(super) fn serve(
    caller: &Caller,
    ssh_client: Option<IpAddr>,
    mut incoming: socket::Incoming,
    cx: &mut App,
) {
    let connected = match precheck(caller.via.as_ref(), peer_serving(cx), incoming.connected()) {
        Ok(connected) => connected,
        Err(refusal) => {
            return incoming.respond(Response::error(refusal.code(), refusal.to_string()));
        }
    };
    let pidfd = incoming.take_pidfd();
    let app = std::process::id();
    let judged = cx
        .background_executor()
        .spawn(async move { judge_now(connected, app, pidfd) });
    cx.spawn(async move |cx| {
        let judged = judged.await;
        cx.update(|cx| incoming.respond(issue(judged, ssh_client, cx)));
    })
    .detach();
}

fn issue(judged: Result<(), Refusal>, ssh_client: Option<IpAddr>, cx: &mut App) -> Response {
    // The link may have been turned off while the ancestry was read.
    let judged = judged.and_then(|()| {
        if peer_serving(cx) {
            Ok(())
        } else {
            Err(Refusal::NotServing)
        }
    });
    if let Err(refusal) = judged {
        tracing::info!(%refusal, "A pairing code over SSH was refused");
        return Response::error(refusal.code(), refusal.to_string());
    }
    let Some(store) = cx
        .try_global::<crate::remote::Remote>()
        .map(|remote| remote.store.clone())
    else {
        return Response::error(ErrorCode::Unsupported, "Remote control is not running");
    };
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        });
    let code = match issue_code(&store, Instant::now(), unix, ssh_client) {
        Ok(code) => code,
        Err(error) => return Response::error(ErrorCode::Failed, error.to_string()),
    };
    tracing::info!("A pairing code for a computer was issued over SSH");
    #[cfg(target_os = "linux")]
    if let Some(login) = cx.try_global::<crate::remote::Login>() {
        login.record_code_issued(ssh_client);
    }
    for window in main_windows(cx) {
        let _ = window.update(cx, |view, _, cx| {
            view.show_flash(
                Flash::warning(tr("A pairing code for a computer was issued over SSH")),
                cx,
            );
        });
    }
    Response::Settings {
        reply: Reply::PairCode { code },
    }
}

/// Starts the SSH pairing, which leaves any code on the screen alone.
pub(super) fn issue_code(
    store: &Store,
    now: Instant,
    unix: i64,
    reported: Option<IpAddr>,
) -> crate::remote::Result<PairCode> {
    let code = store.begin_ssh_pairing(now, unix, reported)?;
    Ok(PairCode {
        expires_in: code.expires.saturating_duration_since(now).as_secs(),
        digits: code.digits,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
