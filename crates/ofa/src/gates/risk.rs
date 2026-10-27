//! Which check commands are risky. A risky one runs only after a checkpoint
//! of its checkout is taken, so the user can roll back what it did.

use std::sync::Mutex;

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
