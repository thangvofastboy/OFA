//! Junk processes: what a closed pane or an earlier OFA left running, found
//! by rules that keep anything they cannot be sure of. This module reads
//! and judges only; stopping and scheduling live beside it.
//!
//! - `facts` reads one listing into what the rules need.
//! - `kinds` names what a process is, and the never-list; `command` reads
//!   a command line for it.
//! - `panes` holds the panes open on each daemon a window is connected to.
//! - `classify` applies the rules to one listing, and keeps what two
//!   listings found alike.
//! - `stop` stops junk processes through pidfds; `docker` finds the
//!   running containers no open project uses.
//! - `sample` is one look for `ofa cleanup junk --list`, never signalled.

mod classify;
mod command;
#[cfg(target_os = "linux")]
mod docker;
mod facts;
#[cfg(target_os = "linux")]
mod job;
mod kinds;
mod panes;
#[cfg(target_os = "linux")]
mod run;
mod sample;
mod stop;

pub(crate) use classify::Why;
#[cfg(target_os = "linux")]
pub(crate) use job::{Setup, Windows, run, sample};
pub(crate) use panes::{Endpoint as PaneEndpoint, PaneSets, View as PaneView};
#[cfg(target_os = "linux")]
pub(crate) use run::{Ended, Report};
pub(crate) use sample::{Sample, Sampled};

#[cfg(test)]
mod tests;

/// How long a run waits between its two looks.
pub(crate) const SECOND_LOOK: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Could not list this machine's processes")]
    Listing(#[source] sysinfo::Error),
    #[error("OFA could not find its own process in the process listing")]
    OwnProcessUnlisted,
    #[error("Junk process clean up never runs as the administrator")]
    RunsAsRoot,
    #[error("Turn junk process clean up on in Settings > Clean up")]
    SettingsOnly,
    #[error(
        "The config does not load now, so this edit may turn junk process clean up on: fix the file by hand, then turn it on in Settings > Clean up"
    )]
    SettingsOnlyUnloadable,
    #[error("This system cannot stop processes safely, so junk process clean up is off")]
    Unsupported,
    #[error("The windows closed during junk process clean up")]
    WindowsGone,
    // keep-sorted end
}
