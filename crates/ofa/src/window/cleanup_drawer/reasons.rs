//! Why an item was left alone, as the drawer's result says it.
use super::rows::kept_reason;
use crate::{
    cleanup::{Changed, Kept, Reason},
    i18n::{tr, trf},
};
use std::error::Error;

fn changed(changed: Changed) -> &'static str {
    match changed {
        Changed::Boot => tr("Herdr restarted since the scan"),
        Changed::Endpoint => tr("Docker now talks to another daemon"),
        Changed::GitKeeps => tr("Git now tracks it or no longer ignores it"),
        Changed::Gone => tr("It is already gone"),
        Changed::Link => tr("It is now a symbolic link"),
        Changed::Manual => tr("It is now installed by hand"),
        Changed::MarkerGone => tr("The file that marks its kind is gone"),
        Changed::Mounted => tr("Something is mounted in it"),
        Changed::Moved => tr("It now resolves somewhere else"),
        Changed::NoLongerDangling => tr("It is in use again"),
        Changed::NoLongerStopped => tr("The container is running again or gone"),
        Changed::NotAutoremovable => tr("Another package needs it again"),
        Changed::NotOld => tr("Something in it changed within the last week"),
        Changed::Owner => tr("It now belongs to another user"),
        Changed::Prune => tr("Git would now prune something else"),
        Changed::RunningKernel => tr("It belongs to the running kernel"),
        Changed::SnapActive => tr("That snap revision is in use again"),
        Changed::Special => tr("It now holds a socket, FIFO or device"),
        Changed::TooMany => tr("It now holds too much to check"),
        Changed::Workspace => tr("The workspace changed since the scan"),
    }
}

/// `error` and its causes, which say what went wrong and where.
fn chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

pub(super) fn text(reason: &Reason) -> String {
    match reason {
        Reason::Busy => tr("Another worktree removal was still waiting").to_owned(),
        Reason::Cancelled => tr("Cancelled").to_owned(),
        Reason::Changed(what) => changed(*what).to_owned(),
        Reason::Failed(error) => trf("Failed: {}", &[&chain(error)]),
        Reason::Focused => tr("You are in that workspace now").to_owned(),
        Reason::Kept(skip) => kept_reason(Kept::Skip(*skip)).to_owned(),
        Reason::NotAuthorized => {
            tr("Not authorized: the administrator password was not given").to_owned()
        }
        Reason::NotLocal => tr("Switch to this machine's local session").to_owned(),
        Reason::PackageManagerBusy => {
            tr("Another package manager was running; nothing was changed").to_owned()
        }
        Reason::Unsupported => tr("Removing this is not supported here").to_owned(),
    }
}

/// A removal the daemon answered with a refusal.
pub(super) fn refused(message: &str) -> String {
    trf(
        "Herdr refused: {}",
        &[&message.chars().take(200).collect::<String>()],
    )
}
