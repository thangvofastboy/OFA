//! Which config folder a located session runs under, when the transcript
//! alone cannot say: claude-swap's profiles share one `projects` folder by
//! symlink, so a transcript found there is `ambiguous`. Decided in this
//! order, each answer checked against the allowed roots:
//! 1. the pane's launch record, for an agent OFA started (`launches`);
//! 2. the path Herdr named the transcript by, which `locate::find` already
//!    trusts (`Session::Path`), so an unambiguous match stands;
//! 3. on Linux, `CLAUDE_CONFIG_DIR` from the pane's `claude` process;
//! 4. otherwise the session stays ambiguous, and callers must not present
//!    the first root's state file as this session's.
use super::{
    environ::ProcessConfig,
    locate::{ConfigDir, ConfigOrigin, Located, Root},
};
use std::path::Path;

/// `located` with its config folder settled by the order above. `process`
/// reads the pane's process environment, and is called only when the
/// launch record and the transcript's path leave the folder open.
pub(crate) fn settle(
    roots: &[Root],
    mut located: Located,
    launch: Option<&Path>,
    process: impl FnOnce() -> Option<ProcessConfig>,
) -> Located {
    if let Some(config) = launch.and_then(|dir| named(roots, dir, &located.transcript)) {
        located.config = config;
        located.ambiguous = false;
        return located;
    }
    if !located.ambiguous {
        return located;
    }
    let config = match process() {
        Some(ProcessConfig::Dir(dir)) => named(roots, &dir, &located.transcript),
        Some(ProcessConfig::Unset) => default(roots, &located.transcript),
        None => None,
    };
    if let Some(config) = config {
        located.config = config;
        located.ambiguous = false;
    }
    located
}

/// The root whose config folder is `dir`, compared once both are resolved,
/// and which holds `transcript`.
fn named(roots: &[Root], dir: &Path, transcript: &Path) -> Option<ConfigDir> {
    if !dir.is_absolute() {
        return None;
    }
    let dir = dir.canonicalize().ok()?;
    roots.iter().find_map(|root| {
        let parent = root.path.parent()?;
        (parent.canonicalize().ok()? == dir && holds(root, transcript)).then(|| ConfigDir {
            dir: parent.to_owned(),
            origin: root.origin.clone(),
        })
    })
}

/// Claude Code's default folder, when it holds `transcript`.
fn default(roots: &[Root], transcript: &Path) -> Option<ConfigDir> {
    roots
        .iter()
        .filter(|root| root.origin == ConfigOrigin::Default)
        .find(|root| holds(root, transcript))
        .and_then(|root| {
            Some(ConfigDir {
                dir: root.path.parent()?.to_owned(),
                origin: ConfigOrigin::Default,
            })
        })
}

fn holds(root: &Root, transcript: &Path) -> bool {
    root.path
        .canonicalize()
        .is_ok_and(|resolved| transcript.starts_with(resolved))
}
