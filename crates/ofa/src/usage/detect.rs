//! Which agents are installed on this machine, from the folder each one
//! keeps under the home directory. Only a folder's existence is checked: no
//! file inside it is opened, so a provider found this way reads nothing and
//! asks for nothing until the config lists it in `show_providers`.
use std::path::Path;

/// Provider id and the home-relative folders that show the agent is installed.
/// Best effort: an agent that keeps its sign-in elsewhere is simply not listed.
const MARKERS: &[(&str, &[&str])] = &[
    ("codex", &[".codex"]),
    ("copilot", &[".config/github-copilot"]),
    ("cursor", &[".cursor"]),
    ("gemini", &[".gemini"]),
    ("kimi", &[".kimi"]),
];

/// Whether `home` holds a folder that marks the provider `id` as installed.
pub(super) fn installed(home: &Path, id: &str) -> bool {
    MARKERS
        .iter()
        .find(|(marker, _)| *marker == id)
        .is_some_and(|(_, folders)| folders.iter().any(|folder| home.join(folder).is_dir()))
}

#[cfg(test)]
pub(super) fn marker_ids() -> impl Iterator<Item = &'static str> {
    MARKERS.iter().map(|(id, _)| *id)
}
