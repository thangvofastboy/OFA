//! Remote-confirmed process termination: verifies that the target PID is
//! still the exact same process (PID + start time) descending from the named
//! pane's shell process, refuses the shell itself or this OFA process, and
//! sends `SIGTERM` to that exact PID only. Always runs off the UI thread.
use super::{Confirmed, Resolved, Unconfirmable};
use crate::processes::{self, Daemon, Identity, Outcome, Refusal};
use std::sync::{Mutex, PoisonError, atomic::AtomicBool};

static KILL_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) name: String,
    pub(crate) pane: String,
    pub(crate) root: Identity,
    pub(crate) victim: Identity,
}

fn map_refusal(refusal: Refusal) -> Unconfirmable {
    match refusal {
        Refusal::Exited | Refusal::RootExited => Unconfirmable::MissingProcess,
        Refusal::Root => Unconfirmable::ProtectedProcess,
        Refusal::Elsewhere => Unconfirmable::Changed,
    }
}

/// Resolves a process under `pane` on this machine's local Herdr daemon.
pub(crate) fn resolve(pane: &str, pid: u32) -> Result<Resolved, Unconfirmable> {
    let daemon = Daemon::for_target(&herdr_client::ConnectTarget::Local)
        .ok_or(Unconfirmable::MissingProcess)?;
    let cancelled = AtomicBool::new(false);
    let root_pid = daemon
        .shell_pid(pane, &cancelled)
        .map_err(|_| Unconfirmable::MissingProcess)?;
    resolve_under_root(pane, root_pid, pid)
}

/// Resolves a process under an already-known `root_pid`.
pub(crate) fn resolve_under_root(
    pane: &str,
    root_pid: u32,
    pid: u32,
) -> Result<Resolved, Unconfirmable> {
    let (root, victim, name) =
        processes::resolve_under_root(root_pid, pid).map_err(map_refusal)?;
    let text = format!("Send SIGTERM to process {name} (PID {pid}) under pane {pane}");
    Ok(Resolved {
        target: Confirmed::KillProcess(Target {
            name,
            pane: pane.to_owned(),
            root,
            victim,
        }),
        text,
    })
}

/// Re-checks the exact process identity and ancestry under a process-kill
/// mutex, then sends `SIGTERM` to that PID only.
pub(crate) fn run(target: &Target, device: &str) -> Result<(), Unconfirmable> {
    let _guard = KILL_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    match processes::kill_exact(target.root, target.victim) {
        Outcome::Signalled => {
            tracing::info!(
                device,
                pane = %target.pane,
                pid = target.victim.pid,
                name = %target.name,
                "A paired device confirmed sending SIGTERM to a process"
            );
            Ok(())
        }
        Outcome::Refused(Refusal::Root) => Err(Unconfirmable::ProtectedProcess),
        Outcome::Refused(Refusal::Exited | Refusal::RootExited | Refusal::Elsewhere) => {
            Err(Unconfirmable::Changed)
        }
        Outcome::Failed => Err(Unconfirmable::Changed),
    }
}
