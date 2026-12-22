//! A profile's isolated session directory, which Claude Code reads as its
//! `CLAUDE_CONFIG_DIR`, and getting it ready through claude-swap.
use super::{Error, Result, profiles_dir};
use crate::company::valid_name;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// How long one `swap.js` run may take. A hung one (a lock wait, a network
/// stall, a prompt) is ended rather than holding its worker forever.
pub(super) const SWAP_TIMEOUT: Duration = Duration::from_secs(30);
/// Bytes of each of `swap.js`'s outputs kept.
const SWAP_OUTPUT: usize = 64 * 1024;

/// A session directory that holds a login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionDir(pub(crate) PathBuf);

/// Where claude-swap keeps `profile`'s session, whether or not it exists.
pub(crate) fn session_dir(home: &Path, profile: &str) -> Result<PathBuf> {
    if !valid_name(profile) {
        return Err(Error::BadName {
            profile: profile.to_owned(),
        });
    }
    Ok(profiles_dir(home).join(".sessions").join(profile))
}

/// Makes `profile`'s session ready and returns it. A session that already
/// holds a token is used as it is: claude-swap's `run` rewrites them from
/// the profile, which would replace a token a running agent has refreshed
/// with an older one. Blocks while `swap.js` runs.
pub(crate) fn prepare(home: &Path, profile: &str, swap_js: Option<&Path>) -> Result<SessionDir> {
    let dir = session_dir(home, profile)?;
    if !profiles_dir(home).join(format!("{profile}.json")).is_file() {
        return Err(Error::NoProfile {
            profile: profile.to_owned(),
        });
    }
    if holds_token(&dir) {
        return Ok(SessionDir(dir));
    }
    let swap_js = swap_js.ok_or(Error::NotInstalled)?;
    // `run NAME -- true` prepares the session, runs nothing, and syncs back.
    run_swap(
        "node",
        swap_js,
        &["run", profile, "--", "true"],
        SWAP_TIMEOUT,
        |detail| Error::Prepare {
            profile: profile.to_owned(),
            detail,
        },
    )?;
    Ok(SessionDir(dir))
}

/// Whether `dir`'s credentials still carry an access token. Claude Code
/// blanks them when a refresh fails, and nothing is lost by rewriting a
/// blank login from the profile; a kept one stays, as it may be newer.
/// macOS keeps the live token in the Keychain, so there any file counts.
fn holds_token(dir: &Path) -> bool {
    const LIMIT: u64 = 1024 * 1024;
    let file = dir.join(".credentials.json");
    if cfg!(target_os = "macos") {
        return file.is_file();
    }
    let Ok(meta) = std::fs::metadata(&file) else {
        return false;
    };
    if !meta.is_file() || meta.len() > LIMIT {
        return meta.is_file();
    }
    std::fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|json| {
            json.pointer("/claudeAiOauth/accessToken")
                .and_then(serde_json::Value::as_str)
                .map(|token| !token.is_empty())
        })
        .unwrap_or(false)
}

/// Runs `program swap_js args`, bounded in time and output. A run that fails
/// becomes `failed` with the start of its complaint, cut to 300 characters.
pub(super) fn run_swap(
    program: &str,
    swap_js: &Path,
    args: &[&str],
    timeout: Duration,
    failed: impl FnOnce(String) -> Error,
) -> Result<()> {
    let mut command = std::process::Command::new(program);
    command.arg(swap_js).args(args);
    let (status, stderr) = match crate::process::run_command(command, "", timeout, SWAP_OUTPUT) {
        Ok(output) => (output.status, output.stderr),
        // Something it left running holds the pipes; how it ended still counts.
        Err(crate::process::Error::Held { status }) => (status, Vec::new()),
        Err(crate::process::Error::TimedOut) => {
            return Err(Error::TimedOut {
                path: swap_js.to_owned(),
            });
        }
        Err(crate::process::Error::Spawn(source)) => {
            return Err(Error::Run {
                path: swap_js.to_owned(),
                source,
            });
        }
    };
    if status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&stderr);
    Err(failed(detail.trim().chars().take(300).collect()))
}

/// The most directory entries one search looks at.
const MAX_ENTRIES: usize = 4000;
/// How deep under the plugins directory a search goes.
const MAX_DEPTH: usize = 8;

/// claude-swap's `swap.js`: the file `CLAUDE_SWAP_JS` names, else the one in
/// the version Claude Code has installed, else one found under its plugins
/// directory next to a `.claude-plugin` manifest. Blocks on a bounded
/// directory walk.
pub(crate) fn find_swap_js(home: &Path, from_env: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = from_env {
        return path.is_file().then(|| path.to_owned());
    }
    let plugins = home.join(".claude").join("plugins");
    // The cache keeps every version ever installed, and a walk meets the
    // oldest first; the installed list names the one Claude Code runs.
    if let Some(path) = installed(&plugins) {
        return Some(path);
    }
    let mut seen = 0;
    search(&plugins, 0, &mut seen)
}

/// The installed plugin whose directory holds `swap.js` beside a plugin
/// manifest, as the walk requires, from Claude Code's `installed_plugins.json`.
fn installed(plugins: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(plugins.join("installed_plugins.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let entries = value.get("plugins")?.as_object()?;
    entries
        .values()
        .filter_map(serde_json::Value::as_array)
        .flatten()
        .filter_map(|entry| entry.get("installPath")?.as_str())
        .map(Path::new)
        .find(|dir| {
            dir.join("swap.js").is_file()
                && dir.join(".claude-plugin").join("plugin.json").is_file()
        })
        .map(|dir| dir.join("swap.js"))
}

fn search(dir: &Path, depth: usize, seen: &mut usize) -> Option<PathBuf> {
    if depth > MAX_DEPTH {
        return None;
    }
    let candidate = dir.join("swap.js");
    if candidate.is_file() && dir.join(".claude-plugin").join("plugin.json").is_file() {
        return Some(candidate);
    }
    let mut subdirectories = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        *seen += 1;
        if *seen > MAX_ENTRIES {
            return None;
        }
        // A symlink is not followed, so a loop cannot trap the walk.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            subdirectories.push(entry.path());
        }
    }
    subdirectories.sort();
    subdirectories
        .into_iter()
        .find_map(|sub| search(&sub, depth + 1, seen))
}
