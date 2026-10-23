//! Switching the account Claude Code starts from, as `/profile <name>` does:
//! runs claude-swap's `swap.js <name>`. Unlike a session (`prepare`), this
//! changes the account every Claude Code on this machine uses from now on.
use super::{Error, Result, profiles_dir, session::session_dir};
use std::{
    path::Path,
    process::{Command, Stdio},
};

/// Switches to `profile`. Blocks while `swap.js` runs, so call it from a worker.
pub(crate) fn switch(home: &Path, profile: &str, swap_js: Option<&Path>) -> Result<()> {
    // Validates the name the same way a session does, before it reaches a command line.
    session_dir(home, profile)?;
    if !profiles_dir(home).join(format!("{profile}.json")).is_file() {
        return Err(Error::NoProfile {
            profile: profile.to_owned(),
        });
    }
    let swap_js = swap_js.ok_or(Error::NotInstalled)?;
    // The same command `/profile <name>` runs: `swap.js swap <name>`.
    let output = Command::new("node")
        .arg(swap_js)
        .args(["swap", profile])
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Run {
            path: swap_js.to_owned(),
            source,
        })?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Switch {
            profile: profile.to_owned(),
            detail: detail.trim().chars().take(300).collect(),
        });
    }
    Ok(())
}

/// The profile claude-swap says is in use, when it is still there. Reads
/// the default pointer only; a session's own pointer is not this.
pub(crate) fn current(home: &Path) -> Option<String> {
    let name = std::fs::read_to_string(profiles_dir(home).join(".current")).ok()?;
    let name = name.trim();
    (!name.is_empty() && profiles_dir(home).join(format!("{name}.json")).is_file())
        .then(|| name.to_owned())
}
