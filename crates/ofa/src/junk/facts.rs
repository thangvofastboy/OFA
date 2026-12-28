//! What one listing says about each process, and nothing more: the facts
//! the rules of `classify` read. A fact that cannot be read is unknown
//! (`None`), never a guess: an unreadable tty is not "no tty", and every
//! rule keeps a process whose fact it needs is unknown.

use super::{Error, kinds::Names};
use crate::processes::{Identity, identity, marker};
use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// Arguments kept for matching, and the characters kept of each. They are
/// matched only, never stored or shown.
const ARG_LIMIT: usize = 32;
const ARG_CHARS: usize = 512;
const PANE_ID_LIMIT: usize = 256;
const SOCKET_LIMIT: usize = 4096;
const PANE_KEY: &str = "HERDR_PANE_ID";
const SOCKET_KEY: &str = "HERDR_SOCKET_PATH";

/// One process, as the rules see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProcFacts {
    pub(super) argv: Vec<String>,
    pub(super) euid: Option<u32>,
    /// The executable's basename.
    pub(super) exe: Option<String>,
    pub(super) identity: Identity,
    pub(super) memory: u64,
    pub(super) name: String,
    pub(super) owner: Owner,
    pub(super) pane_id: Option<String>,
    pub(super) parent: Option<u32>,
    pub(super) sighup_ignored: Option<bool>,
    /// The daemon's API socket its pane named (`HERDR_SOCKET_PATH`).
    pub(super) socket: Option<PathBuf>,
    /// Start time in clock ticks since boot.
    pub(super) ticks: Option<u64>,
    /// Whether it has a controlling terminal.
    pub(super) tty: Option<bool>,
    pub(super) uid: Option<u32>,
}

impl ProcFacts {
    /// `None` without a start time in ticks: never a candidate.
    pub(super) fn key(&self) -> Option<ProcKey> {
        Some(ProcKey {
            pid: self.identity.pid,
            ticks: self.ticks?,
        })
    }

    pub(super) fn names(&self) -> Names<'_> {
        Names {
            argv0: self.argv.first().map_or("", String::as_str),
            exe: self.exe.as_deref(),
            name: &self.name,
        }
    }
}

/// What a process's `OFA_TOOL_OWNER` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owner {
    By(Identity),
    Unmarked,
    /// Set, but not one readable mark: never junk.
    Unknown,
}

/// The three variables kept of a process's environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Env {
    pub(super) owner: Owner,
    pub(super) pane_id: Option<String>,
    pub(super) socket: Option<PathBuf>,
}

/// One variable as the environment holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen<'a> {
    Absent,
    Value(&'a str),
    /// Twice, too long, or not UTF-8.
    Unknown,
}

impl<'a> Seen<'a> {
    fn add(self, value: &'a str, limit: usize) -> Self {
        match self {
            Self::Absent if value.len() <= limit => Self::Value(value),
            _ => Self::Unknown,
        }
    }

    fn value(self) -> Option<&'a str> {
        match self {
            Self::Value(value) if !value.is_empty() => Some(value),
            _ => None,
        }
    }
}

/// Keeps the three variables of `environ` and drops the rest.
pub(super) fn env(environ: &[impl AsRef<OsStr>]) -> Env {
    let (mut pane, mut socket, mut owner) = (Seen::Absent, Seen::Absent, Seen::Absent);
    for entry in environ.iter().map(AsRef::as_ref) {
        // Keys are ASCII, so a lossy copy still names them; a value that
        // is not UTF-8 is then unknown.
        let Some(text) = entry.to_str() else {
            let lossy = entry.to_string_lossy();
            let Some((key, _)) = lossy.split_once('=') else {
                continue;
            };
            for (slot, name) in [
                (&mut pane, PANE_KEY),
                (&mut socket, SOCKET_KEY),
                (&mut owner, marker::KEY),
            ] {
                if key == name {
                    *slot = Seen::Unknown;
                }
            }
            continue;
        };
        let Some((key, value)) = text.split_once('=') else {
            continue;
        };
        match key {
            PANE_KEY => pane = pane.add(value, PANE_ID_LIMIT),
            SOCKET_KEY => socket = socket.add(value, SOCKET_LIMIT),
            // A mark's own parse bounds its length.
            marker::KEY => owner = owner.add(value, usize::MAX),
            _ => {}
        }
    }
    Env {
        owner: match owner {
            Seen::Absent => Owner::Unmarked,
            Seen::Value(value) => {
                marker::parse(OsStr::new(value)).map_or(Owner::Unknown, Owner::By)
            }
            Seen::Unknown => Owner::Unknown,
        },
        pane_id: pane.value().map(str::to_owned),
        socket: socket.value().map(PathBuf::from),
    }
}

/// A process by its pid and its start time in clock ticks since boot
/// (`/proc/<pid>/stat` field 22). Unlike the seconds a listing reports,
/// which add a boot time that can move between listings, ticks never
/// change for one process, so two looks key their candidates by them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ProcKey {
    pub(crate) pid: u32,
    pub(crate) ticks: u64,
}

/// What `/proc/<pid>/stat` says. The name in field 2 may hold spaces and
/// parentheses, so the fields are counted after its last `)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Stat {
    /// The parent pid (field 4); 0 for a process with no parent.
    pub(super) parent: Option<u32>,
    /// Start time in clock ticks since boot (field 22).
    pub(super) ticks: Option<u64>,
    /// Whether it has a controlling terminal (`tty_nr`, field 7).
    pub(super) tty: Option<bool>,
}

impl Stat {
    /// The stat, if it describes the process the listing saw: a parent
    /// other than the listing's means the pid was reused between the
    /// listing and this read, and every fact of it is unknown.
    pub(super) fn of_listed(self, listed_parent: Option<u32>) -> Self {
        if self.parent == Some(listed_parent.unwrap_or(0)) {
            self
        } else {
            Self::default()
        }
    }

    pub(super) fn parse(stat: &str) -> Self {
        let Some((_, after)) = stat.rsplit_once(')') else {
            return Self::default();
        };
        // Field 3 (the state) is the first after the name.
        let field = |number: usize| after.split_whitespace().nth(number - 3);
        Self {
            parent: field(4).and_then(|parent| parent.parse().ok()),
            ticks: field(22).and_then(|ticks| ticks.parse().ok()),
            tty: field(7)
                .and_then(|tty| tty.parse::<i64>().ok())
                .map(|tty| tty != 0),
        }
    }
}

/// What `/proc/<pid>/status` says about a process's users and signals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Status {
    pub(super) euid: Option<u32>,
    pub(super) sighup_ignored: Option<bool>,
    pub(super) uid: Option<u32>,
}

impl Status {
    pub(super) fn parse(status: &str) -> Self {
        let line = |label: &str| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(label))
                .map(str::trim)
        };
        let ids = line("Uid:").and_then(|ids| {
            let mut ids = ids.split_whitespace().map(|id| id.parse::<u32>().ok());
            Some((ids.next()??, ids.next()??))
        });
        // SIGHUP is signal 1, bit 0 of the mask.
        let sighup_ignored = line("SigIgn:")
            .and_then(|mask| u64::from_str_radix(mask, 16).ok())
            .map(|mask| mask & 1 == 1);
        Self {
            euid: ids.map(|(_, euid)| euid),
            sighup_ignored,
            uid: ids.map(|(uid, _)| uid),
        }
    }
}

/// The first arguments, each cut to a bound. A cut argument ends in `…`, so
/// no rule matches its end or the whole of it.
pub(super) fn bounded_argv(cmd: &[OsString]) -> Vec<String> {
    cmd.iter()
        .take(ARG_LIMIT)
        .map(|arg| {
            let arg = arg.to_string_lossy();
            let mut kept: String = arg.chars().take(ARG_CHARS).collect();
            if kept.len() < arg.len() {
                kept.push(super::command::CUT);
            }
            kept
        })
        .collect()
}

/// Lists every process with its facts. The listing holds every process's
/// whole environment, so it is dropped as soon as the facts are taken.
/// Blocking: call it off the UI thread.
pub(super) fn list() -> Result<Vec<ProcFacts>, Error> {
    let mut system = System::new().map_err(Error::Listing)?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_memory()
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_environ(UpdateKind::OnlyIfNotSet)
            .with_exe(UpdateKind::OnlyIfNotSet),
    );
    Ok(system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .map(|process| {
            let identity = identity(process);
            let parent = process.parent().map(Pid::as_u32);
            let (stat, status) = read_proc(identity.pid);
            let stat = stat.of_listed(parent);
            let env = env(process.environ());
            ProcFacts {
                argv: bounded_argv(process.cmd()),
                euid: status.euid,
                exe: process
                    .exe()
                    .and_then(|exe| exe.file_name())
                    .map(|name| name.to_string_lossy().into_owned()),
                identity,
                memory: process.memory(),
                name: process
                    .name()
                    .to_string_lossy()
                    .chars()
                    .take(ARG_CHARS)
                    .collect(),
                owner: env.owner,
                pane_id: env.pane_id,
                parent,
                sighup_ignored: status.sighup_ignored,
                socket: env.socket,
                ticks: stat.ticks,
                tty: stat.tty,
                uid: status.uid,
            }
        })
        .collect())
}

/// The stat and status of `pid`, read with bounds. The stat is read again
/// after the status: another start time means the pid was reused between
/// the reads, and both read as unknown. A pid reused between the listing
/// and these reads is caught later: the stop re-lists and signals through
/// a pidfd (J3.T7).
#[cfg(target_os = "linux")]
fn read_proc(pid: u32) -> (Stat, Status) {
    use std::io::Read as _;
    const STAT_LIMIT: u64 = 4096;
    const STATUS_LIMIT: u64 = 16 * 1024;
    let read = |file: &str, limit: u64| {
        let mut bytes = Vec::new();
        std::fs::File::open(format!("/proc/{pid}/{file}"))
            .and_then(|handle| handle.take(limit).read_to_end(&mut bytes))
            .ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let stat = || read("stat", STAT_LIMIT).as_deref().map(Stat::parse);
    let before = stat().unwrap_or_default();
    let status = read("status", STATUS_LIMIT)
        .as_deref()
        .map(Status::parse)
        .unwrap_or_default();
    match stat() {
        Some(after) if after.ticks.is_some() && after.ticks == before.ticks => (before, status),
        _ => (Stat::default(), Status::default()),
    }
}

/// Off Linux nothing is read, so every process is kept.
#[cfg(not(target_os = "linux"))]
fn read_proc(_pid: u32) -> (Stat, Status) {
    (Stat::default(), Status::default())
}
