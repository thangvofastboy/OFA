//! The processes running under one root, with CPU and memory, and a way to
//! signal exactly the ones the user picked. The root is a pane's own process
//! (usually the shell or agent Herdr started), or this app, whose children
//! are the language servers, debug adapters and tools it started.
//!
//! Herdr names a pane's process; its GUI connection does not carry process
//! details, so a worker asks the `herdr` CLI (`pane process-info`) as Teleport
//! does, then lists this machine's processes with `sysinfo` and keeps the
//! root's subtree. Only a daemon on this machine is watched: a remote pane's
//! pids mean nothing here. The worker samples every couple of seconds while a
//! process list is open, and stops when it closes.

pub(crate) mod marker;
mod tree;

#[cfg(test)]
mod tests;

use crate::Result;
use herdr_client::{ConnectTarget, ScriptHost, ScriptLimits, run_script, shell_quote};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind};
pub(crate) use tree::{Entry, Identity, Listing, Refusal, Row};

/// Why a process list could not be read or a kill sent.
#[derive(Debug, thiserror::Error)]
pub enum ProcessesError {
    // keep-sorted start
    #[error("Herdr's answer about the pane's process was not understood.")]
    Answer(#[source] serde_json::Error),
    #[error("Still ending the last processes. Try again in a moment.")]
    Busy,
    #[error("The herdr executable's path is not valid UTF-8.")]
    Executable,
    #[error("Herdr did not name a process for this pane.")]
    NoRoot,
    #[error("Could not ask Herdr which process the pane runs.")]
    Query(#[source] herdr_client::Error),
    #[error("The pane's process has exited.")]
    RootExited,
    #[error("The process list stopped updating. Reopen it to try again.")]
    Stopped,
    #[error("Could not start watching the pane's processes.")]
    Worker(#[source] std::io::Error),
    // keep-sorted end
}

const INTERVAL: Duration = Duration::from_secs(2);
/// A failed lookup is tried again after this long.
const RETRY: Duration = Duration::from_secs(10);
/// After a kill, and while the first usage is measured, the next listing
/// comes sooner. Above `sysinfo`'s shortest CPU interval on every platform.
const SETTLE: Duration = Duration::from_millis(300);
/// `sysinfo` reports a process's CPU from its third listing: the first finds
/// it, the second records its CPU time, the third compares with that.
const MEASURED_AFTER: u8 = 2;
/// Rows shown; a runaway fork still counts in the totals.
const ROW_LIMIT: usize = 200;
/// A command line is display text; longer ones are cut.
const COMMAND_LIMIT: usize = 512;
const QUERY_LIMITS: ScriptLimits = ScriptLimits {
    output: 256 * 1024,
    idle: Duration::from_secs(10),
};

/// The daemon a pane belongs to, as its `herdr` CLI addresses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Daemon {
    Default,
    Session(String),
}

impl Daemon {
    /// None for a daemon on another machine, or behind a custom socket the
    /// CLI cannot be pointed at: its pids are not this machine's to list.
    /// None everywhere but Linux and macOS, whose `/bin/sh` runs the CLI.
    pub(crate) fn for_target(target: &ConnectTarget) -> Option<Self> {
        if !cfg!(any(target_os = "linux", target_os = "macos")) {
            return None;
        }
        match target {
            ConnectTarget::Local => Some(Self::Default),
            ConnectTarget::Session { name, .. } => Some(Self::Session(name.clone())),
            ConnectTarget::Ssh { .. } | ConnectTarget::Wsl { .. } | ConnectTarget::Socket(_) => {
                None
            }
        }
    }

    /// The script asking this daemon about `pane`'s process.
    fn script(&self, executable: &Path, pane: &str) -> Result<String> {
        let executable = executable.to_str().ok_or(ProcessesError::Executable)?;
        let session = match self {
            Self::Default => String::new(),
            Self::Session(name) => format!(" --session {}", shell_quote(name)),
        };
        Ok(format!(
            "exec {}{session} pane process-info --pane {}\n",
            shell_quote(executable),
            shell_quote(pane)
        ))
    }

    /// Blocking: runs the CLI and waits for its answer.
    fn process_info(
        &self,
        pane: &str,
        cancelled: &AtomicBool,
    ) -> Result<crate::teleport::ProcessInfo> {
        let script = self.script(&crate::daemon::executable(), pane)?;
        let mut output = Vec::new();
        run_script(
            ScriptHost::Local,
            &script,
            std::io::empty(),
            &mut output,
            QUERY_LIMITS,
            cancelled,
        )
        .map_err(ProcessesError::Query)?;
        serde_json::from_slice::<crate::teleport::Envelope<crate::teleport::ProcessInfoResult>>(
            &output,
        )
        .map(|envelope| envelope.result.process_info)
        .map_err(|source| ProcessesError::Answer(source).into())
    }
}

/// Whose processes a worker lists.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Root {
    /// A pane's process on a daemon of this machine.
    Pane { daemon: Daemon, pane: String },
    /// This app's own process. It is listed but never signalled: quitting
    /// is the app's to do.
    App,
}

impl Root {
    /// The root's pid and the pids in its terminal's foreground job.
    fn find(&self, cancelled: &AtomicBool) -> Result<(u32, Vec<u32>)> {
        match self {
            Self::Pane { daemon, pane } => {
                let info = daemon.process_info(pane, cancelled)?;
                let root = info.shell_pid.ok_or(ProcessesError::NoRoot)?;
                Ok((root, info.foreground_pids()))
            }
            Self::App => Ok((std::process::id(), Vec::new())),
        }
    }

    fn thread_name(&self) -> &'static str {
        match self {
            Self::Pane { .. } => "herdr-pane-processes",
            Self::App => "ofa-app-processes",
        }
    }
}

/// Share of one core: whole percents once they are large.
pub(crate) fn cpu_text(cpu: Option<f32>) -> String {
    match cpu {
        None => "–".into(),
        Some(cpu) if cpu < 9.95 => format!("{cpu:.1}%"),
        Some(cpu) => format!("{cpu:.0}%"),
    }
}

pub(crate) fn memory_text(bytes: u64) -> String {
    const MIB: f64 = (1u64 << 20) as f64;
    let mib = bytes as f64 / MIB;
    if mib >= 1024. {
        format!("{:.1} GB", mib / 1024.)
    } else if mib >= 10. {
        format!("{mib:.0} MB")
    } else {
        format!("{mib:.1} MB")
    }
}

/// What became of one process the user asked to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Sent SIGTERM (terminated, on Windows).
    Signalled,
    /// The OS refused the signal, typically for another user's process.
    Failed,
    Refused(Refusal),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Kill(Vec<Identity>),
}

pub(crate) enum Update {
    Listing(Result<Listing>),
    Killed(Vec<(Identity, Outcome)>),
}

/// One pane's worker. Dropping it stops the worker without waiting for it.
pub(crate) struct Watch {
    commands: mpsc::SyncSender<Command>,
    updates: mpsc::Receiver<Update>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Watch {
    /// Abandons a CLI call in flight; the closed channel ends the loop.
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

impl Watch {
    pub(crate) fn start(daemon: Daemon, pane: String) -> Result<Self> {
        Self::spawn(Root::Pane { daemon, pane })
    }

    /// Lists this app's own process and every process it started.
    pub(crate) fn app() -> Result<Self> {
        Self::spawn(Root::App)
    }

    fn spawn(root: Root) -> Result<Self> {
        let (commands, received) = mpsc::sync_channel(1);
        let (sender, updates) = mpsc::sync_channel(4);
        let cancelled = Arc::new(AtomicBool::new(false));
        let shared = cancelled.clone();
        thread::Builder::new()
            .name(root.thread_name().into())
            .spawn(move || run(&root, &received, &sender, &shared))
            .map_err(ProcessesError::Worker)?;
        Ok(Self {
            commands,
            updates,
            cancelled,
        })
    }

    /// Asks the worker to signal exactly `victims`, after checking each is
    /// still the process listed and still below the pane's process.
    pub(crate) fn kill(&self, victims: Vec<Identity>) -> Result<()> {
        self.commands
            .try_send(Command::Kill(victims))
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => ProcessesError::Busy.into(),
                mpsc::TrySendError::Disconnected(_) => ProcessesError::Stopped.into(),
            })
    }

    /// The worker's next answer, if one is ready.
    pub(crate) fn try_update(&self) -> Result<Option<Update>> {
        match self.updates.try_recv() {
            Ok(update) => Ok(Some(update)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(ProcessesError::Stopped.into()),
        }
    }

    /// A watch with no worker: the test plays the worker's part.
    #[cfg(test)]
    pub(crate) fn fake() -> (Self, mpsc::SyncSender<Update>, mpsc::Receiver<Command>) {
        let (commands, received) = mpsc::sync_channel(1);
        let (sender, updates) = mpsc::sync_channel(4);
        (
            Self {
                commands,
                updates,
                cancelled: Arc::new(AtomicBool::new(false)),
            },
            sender,
            received,
        )
    }
}

fn run(
    root_of: &Root,
    commands: &mpsc::Receiver<Command>,
    updates: &mpsc::SyncSender<Update>,
    cancelled: &AtomicBool,
) {
    let mut system = match System::new() {
        Ok(system) => system,
        Err(error) => {
            // The list shows why; a closed list has nothing left to tell.
            let _ = updates.send(Update::Listing(Err(crate::Error::SystemInfo(error))));
            return;
        }
    };
    let mut sightings = HashMap::new();
    let mut listed = 0;
    let mut root = None;
    let mut due = Instant::now();
    loop {
        match commands.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(Command::Kill(victims)) => {
                let outcomes = kill(&mut system, root, &victims);
                // Blocks while the UI is behind; a closed list ends it.
                if updates.send(Update::Killed(outcomes)).is_err() {
                    return;
                }
                due = Instant::now() + SETTLE;
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let result = sample(root_of, &mut system, &mut sightings, cancelled);
        // Without a current listing nothing is known to be below the pane,
        // so kills are refused until the next one.
        root = result.as_ref().ok().and_then(Listing::root);
        due = Instant::now()
            + match &result {
                Err(_) => RETRY,
                // Only on opening: processes appearing later wait for the
                // usual interval, however many a build starts.
                Ok(_) if listed < MEASURED_AFTER => {
                    listed += 1;
                    SETTLE
                }
                Ok(_) => crate::power::scale(INTERVAL),
            };
        if updates.send(Update::Listing(result)).is_err() {
            return;
        }
    }
}

fn sample(
    root_of: &Root,
    system: &mut System,
    sightings: &mut HashMap<Identity, u8>,
    cancelled: &AtomicBool,
) -> Result<Listing> {
    let (root, foreground) = root_of.find(cancelled)?;
    refresh(system);
    let previous = std::mem::take(sightings);
    let entries = system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .map(|process| {
            let identity = identity(process);
            (process, identity, sight(&previous, sightings, identity))
        })
        .map(|(process, identity, measured)| Entry {
            identity,
            parent: process.parent().map(Pid::as_u32),
            name: display(process.name().to_string_lossy().chars()),
            command: display(
                process
                    .cmd()
                    .iter()
                    .map(|arg| arg.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars(),
            ),
            cpu: measured.then(|| process.cpu_usage().max(0.)),
            memory: process.memory(),
        });
    tree::listing(entries, root, &foreground, ROW_LIMIT)
        .ok_or_else(|| ProcessesError::RootExited.into())
}

/// Records that `identity` is listed now, given how often the last listing
/// had seen it; true once its CPU usage is measured.
fn sight(
    previous: &HashMap<Identity, u8>,
    sightings: &mut HashMap<Identity, u8>,
    identity: Identity,
) -> bool {
    let seen = previous.get(&identity).copied().unwrap_or(0);
    sightings.insert(identity, seen.saturating_add(1).min(MEASURED_AFTER));
    seen >= MEASURED_AFTER
}

/// Lists every process. A kill's check refreshes the same way as a sample:
/// macOS measures CPU from the last refresh of any kind, so a lighter one in
/// between would skew the next sample's usage.
fn refresh(system: &mut System) {
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_cmd(UpdateKind::OnlyIfNotSet),
    );
}

pub(crate) fn identity(process: &sysinfo::Process) -> Identity {
    Identity {
        pid: process.pid().as_u32(),
        started: process.start_time(),
    }
}

/// Names and arguments are the processes' own, untrusted text: bounded, and
/// with control characters shown as spaces.
fn display(text: impl Iterator<Item = char>) -> String {
    text.take(COMMAND_LIMIT)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Signals each of `victims` that is still the process listed, below `root`.
/// A fresh listing guards against pids reused since the user chose; the
/// signal goes to that exact pid, never to a group or a name.
fn kill(
    system: &mut System,
    root: Option<Identity>,
    victims: &[Identity],
) -> Vec<(Identity, Outcome)> {
    refresh(system);
    let table: HashMap<u32, (Option<u32>, u64)> = system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .map(|process| {
            (
                process.pid().as_u32(),
                (process.parent().map(Pid::as_u32), process.start_time()),
            )
        })
        .collect();
    victims
        .iter()
        .map(|victim| {
            let checked = root
                .ok_or(Refusal::RootExited)
                .and_then(|root| tree::check(&table, root, *victim));
            let outcome = match checked {
                Ok(()) => signal(system, victim.pid),
                Err(refusal) => Outcome::Refused(refusal),
            };
            (*victim, outcome)
        })
        .collect()
}

fn signal(system: &System, pid: u32) -> Outcome {
    let Some(process) = system.process(Pid::from_u32(pid)) else {
        return Outcome::Refused(Refusal::Exited);
    };
    // SIGTERM lets the process clean up. Windows has no such signal, and
    // terminates the process instead.
    if process
        .kill_with(Signal::Term)
        .unwrap_or_else(|| process.kill())
    {
        Outcome::Signalled
    } else {
        Outcome::Failed
    }
}

/// Resolves `(root, victim, display_name)` for a process under `root_pid`,
/// refusing the root itself, this OFA process, missing PIDs, and PIDs outside
/// the root's subtree.
pub(crate) fn resolve_under_root(
    root_pid: u32,
    victim_pid: u32,
) -> std::result::Result<(Identity, Identity, String), Refusal> {
    if victim_pid == root_pid || victim_pid == std::process::id() {
        return Err(Refusal::Root);
    }
    let mut system = System::new().map_err(|_| Refusal::RootExited)?;
    refresh(&mut system);
    let table = snapshot_table(&system);
    let Some((_, root_started)) = table.get(&root_pid).copied() else {
        return Err(Refusal::RootExited);
    };
    let Some((_, victim_started)) = table.get(&victim_pid).copied() else {
        return Err(Refusal::Exited);
    };
    let root = Identity {
        pid: root_pid,
        started: root_started,
    };
    let victim = Identity {
        pid: victim_pid,
        started: victim_started,
    };
    tree::check(&table, root, victim)?;
    let name = system
        .process(Pid::from_u32(victim_pid))
        .map(|process| display(process.name().to_string_lossy().chars()))
        .unwrap_or_else(|| "process".to_owned());
    Ok((root, victim, name))
}

/// Re-checks `(root, victim)` against a fresh process table and sends
/// `SIGTERM` to that exact PID only.
pub(crate) fn kill_exact(root: Identity, victim: Identity) -> Outcome {
    if victim.pid == root.pid || victim.pid == std::process::id() {
        return Outcome::Refused(Refusal::Root);
    }
    let Ok(mut system) = System::new() else {
        return Outcome::Failed;
    };
    refresh(&mut system);
    let table = snapshot_table(&system);
    match tree::check(&table, root, victim) {
        Ok(()) => signal(&system, victim.pid),
        Err(refusal) => Outcome::Refused(refusal),
    }
}

fn snapshot_table(system: &System) -> HashMap<u32, (Option<u32>, u64)> {
    system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .map(|process| {
            (
                process.pid().as_u32(),
                (process.parent().map(Pid::as_u32), process.start_time()),
            )
        })
        .collect()
}

impl Daemon {
    /// Blocking: asks Herdr for the pane's shell PID.
    pub(crate) fn shell_pid(&self, pane: &str, cancelled: &AtomicBool) -> Result<u32> {
        let info = self.process_info(pane, cancelled)?;
        info.shell_pid.ok_or_else(|| ProcessesError::NoRoot.into())
    }
}
