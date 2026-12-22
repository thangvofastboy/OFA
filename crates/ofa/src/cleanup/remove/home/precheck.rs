//! What a home entry's scope must still hold just before its removal, past
//! what every entry is checked for: a snap revision still not installed, a
//! toolchain still neither the default nor an override, and no Rust tool
//! running, since one may run from it. Read through paths, so it only ever
//! refuses; the removal itself still goes through file descriptors. Other
//! scopes check nothing here.

use super::{
    super::{Changed, Reason},
    Error,
};
use crate::cleanup::home::{
    Entry, Scope, TOOLCHAINS,
    procs::{any_running, processes},
    rustup, snaps,
};
use std::path::Path;

/// Whether `entry` may still be removed, as its scope sees it.
pub(super) fn check(entry: &Entry) -> Result<(), Reason> {
    check_in(entry, Path::new("/"))
}

/// [`check`] on the machine whose root is `root`.
fn check_in(entry: &Entry, root: &Path) -> Result<(), Reason> {
    match entry.scope {
        Scope::OldRevision if !snaps::revision_unused(root, &entry.path) => {
            Err(Reason::Changed(Changed::SnapActive))
        }
        Scope::Toolchain => {
            let kept = rustup::kept(&entry.root).map_err(|source| {
                Reason::Failed(
                    Error::Settings {
                        path: entry.root.join("settings.toml"),
                        source,
                    }
                    .into(),
                )
            })?;
            match entry.path.file_name().and_then(|name| name.to_str()) {
                Some(name) if !kept.holds(name) => {}
                _ => return Err(Reason::Changed(Changed::InUse)),
            }
            // The scan only left it unticked while one ran; which toolchain
            // a running tool came from is not told apart.
            if any_running(TOOLCHAINS, &processes(&root.join("proc"), &|| false)) {
                return Err(Reason::Changed(Changed::ToolchainRunning));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
