//! Why an item was left alone, as the drawer's result says it.
use super::rows::kept_reason;
#[cfg(target_os = "linux")]
use crate::cleanup::StopError;
use crate::{
    cleanup::{Changed, Kept, Reason, RemoteFailure, RemoveError},
    i18n::{tr, trf},
};
use std::error::Error;

fn changed(changed: Changed) -> &'static str {
    match changed {
        Changed::Boot => tr("Herdr restarted since the scan"),
        Changed::Endpoint => tr("Docker now talks to another daemon"),
        Changed::GitKeeps => tr("Git now tracks it or no longer ignores it"),
        Changed::Gone => tr("It is already gone"),
        Changed::Home => tr("It is the home folder now, or holds it"),
        Changed::InUse => tr("It is now the default toolchain"),
        Changed::Link => tr("It is now a symbolic link"),
        Changed::Manual => tr("It is now installed by hand"),
        Changed::MarkerGone => tr("The file that marks its kind is gone"),
        Changed::Mounted => tr("Something is mounted in it"),
        Changed::Moved => tr("It now resolves somewhere else"),
        Changed::Name => tr("Its name now holds a character that cannot be checked safely"),
        Changed::NoLongerDangling => tr("It is in use again"),
        Changed::NoLongerRunning => tr("It stopped, restarted or is gone"),
        Changed::NoLongerStopped => tr("The container is running again or gone"),
        Changed::NoLongerUnused => tr("It is in use again"),
        Changed::NotAutoremovable => tr("Another package needs it again"),
        Changed::NotOld => tr("Something in it changed within the last week"),
        Changed::Opened => tr("A terminal pane is open in it now"),
        Changed::Owner => tr("It now belongs to another user"),
        Changed::Prune => tr("Git would now prune something else"),
        Changed::Replaced => tr("Another folder stands at its path now"),
        Changed::RunningKernel => tr("It belongs to the running kernel"),
        Changed::SnapActive => tr("That snap revision is in use again"),
        Changed::Special => tr("It now holds a socket, FIFO or device"),
        Changed::ToolchainRunning => tr("A Rust tool is running now"),
        Changed::TooMany => tr("It now holds too much to check"),
        Changed::Workspace => tr("The workspace changed since the scan"),
        Changed::Writable => tr("Another user can write the folder that holds it"),
    }
}

/// Why an SSH device left an item, in the user's words.
fn remote(failure: &RemoteFailure) -> &'static str {
    match failure {
        RemoteFailure::Device => tr(
            "The SSH device is not the one the scan ran on, or could not say which it is; nothing was removed. Scan again.",
        ),
        RemoteFailure::Failed => tr("The SSH device could not remove it"),
        RemoteFailure::Input => tr("The SSH device refused the request; nothing was removed"),
        RemoteFailure::NotStarted => tr("The SSH device did not get to it"),
        RemoteFailure::PaneFolder => tr("A pane's folder name cannot be checked safely"),
        RemoteFailure::Partly => tr("It may be partly removed: the SSH device stopped during it"),
        RemoteFailure::Root => tr("The SSH device logs in as root; clean up never runs as root"),
        RemoteFailure::Tools => {
            tr("The SSH device lacks GNU rm, stat, ps, id, df, awk or grep in /usr/bin or /bin")
        }
        RemoteFailure::Unconfirmed => tr(
            "The SSH device stopped before saying what became of it: it may already be gone. Scan again to see.",
        ),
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
        #[cfg(target_os = "linux")]
        Reason::Failed(RemoveError::Stop(StopError::Partial {
            stopped,
            total,
            source,
        })) => {
            let partial = trf("Stopped {} of {} containers", &[stopped, total]);
            match source {
                Some(source) => trf("Failed: {}", &[&format!("{partial}: {}", chain(&**source))]),
                None => partial,
            }
        }
        Reason::Failed(RemoveError::Remote(failure)) => remote(failure).to_owned(),
        Reason::Failed(error) => trf("Failed: {}", &[&chain(error)]),
        Reason::Focused => tr("You are in that workspace now").to_owned(),
        Reason::Kept(skip) => kept_reason(Kept::Skip(*skip)).to_owned(),
        Reason::NotAuthorized => {
            tr("Not authorized: the administrator password was not given").to_owned()
        }
        Reason::Disconnected => tr("The device the scan ran on is not connected").to_owned(),
        Reason::NotAuto => tr("An automatic clean up never removes this").to_owned(),
        Reason::NotLocal => tr("Switch to this machine's local session").to_owned(),
        Reason::OtherDevice => tr("Worktrees skipped: the window shows another device").to_owned(),
        Reason::PackageManagerBusy => {
            tr("Another package manager was running; nothing was changed").to_owned()
        }
        Reason::Unsupported => tr("Removing this is not supported here").to_owned(),
        Reason::WrongDevice => tr("Found on another device; not removed here").to_owned(),
    }
}

/// A removal the daemon answered with a refusal.
pub(super) fn refused(message: &str) -> String {
    trf(
        "Herdr refused: {}",
        &[&message.chars().take(200).collect::<String>()],
    )
}
