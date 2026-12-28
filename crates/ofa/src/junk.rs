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

mod classify;
mod command;
mod facts;
mod kinds;
mod panes;

#[cfg(test)]
mod tests;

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
    // keep-sorted end
}
