//! Restore points for risky commands that OFA runs itself. Only the gates'
//! check command runs unattended here; a command typed into a pane goes to the
//! daemon's shell, which OFA does not see, so it gets no restore point.
//!
//! A restore point is a Git ref to the checkout's tracked changes and HEAD. It
//! does not cover untracked files, and nothing removes the refs, so a risky
//! gate leaves one behind each time it runs.

use std::{
    path::Path,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(test)]
mod tests;

const TIMEOUT: Duration = Duration::from_secs(30);

/// Built-in risky commands: the text to look for, and what it does.
const BUILT_IN: [(&str, &str); 6] = [
    ("rm -rf", "removes files and directories without a prompt"),
    ("rm -fr", "removes files and directories without a prompt"),
    ("git reset --hard", "discards staged and unstaged changes"),
    ("git push --force", "overwrites remote branch history"),
    ("drop database", "deletes database structures"),
    ("git clean -f", "deletes untracked files"),
];

/// Extra patterns from `[undo] patterns`, lowercased, matched as substrings.
static EXTRA: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Replaces the extra patterns. Blank entries are dropped.
pub(crate) fn set_patterns(patterns: &[String]) {
    if let Ok(mut extra) = EXTRA.lock() {
        *extra = patterns
            .iter()
            .map(|pattern| pattern.trim().to_lowercase())
            .filter(|pattern| !pattern.is_empty())
            .collect();
    }
}

/// Why `command` is risky, or none. Matching ignores case.
pub(crate) fn risk(command: &str) -> Option<String> {
    let lower = command.to_lowercase();
    if let Some((needle, effect)) = BUILT_IN.iter().find(|(needle, _)| lower.contains(needle)) {
        return Some(format!("`{needle}` {effect}"));
    }
    if lower.contains("git push") && lower.contains(" -f") {
        return Some("`git push -f` overwrites remote branch history".to_owned());
    }
    let extra = EXTRA.lock().ok()?;
    extra
        .iter()
        .find(|pattern| lower.contains(pattern.as_str()))
        .map(|pattern| format!("matches the configured pattern `{pattern}`"))
}

/// Saves `checkout`'s tracked changes and HEAD under a new ref and returns its
/// name. Leaves the working tree and index as they are.
pub(crate) fn snapshot(checkout: &Path, cancelled: &impl Fn() -> bool) -> crate::Result<String> {
    let path = checkout.to_str().ok_or_else(|| crate::Error::GitFailed {
        operation: "save a restore point",
        details: "the checkout path is not UTF-8".to_owned(),
    })?;
    let deadline = Instant::now() + TIMEOUT;
    let stash = crate::git::git(
        path,
        &["stash", "create"],
        "save a restore point",
        deadline,
        cancelled,
    )?;
    // A clean tree has nothing to stash; HEAD is then the state to return to.
    let commit = if stash.trim().is_empty() {
        crate::git::git(
            path,
            &["rev-parse", "HEAD"],
            "read HEAD",
            deadline,
            cancelled,
        )?
    } else {
        stash
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let name = format!("refs/ofa/restore/{nanos}-{}", std::process::id());
    crate::git::git(
        path,
        &["update-ref", &name, commit.trim()],
        "keep a restore point",
        deadline,
        cancelled,
    )?;
    Ok(name)
}
