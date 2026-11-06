//! The changes the page can make. Each is one command of the tool that owns
//! the thing; names are checked before they reach a command line. Herdr
//! refuses to install or update without a terminal unless given `--yes`, so
//! those pass it: the page has already asked for a second click. Claude's
//! installs do not, so a marketplace command it wants confirmed fails rather
//! than running unseen.

use super::{Error, cli};

/// Longest id or spec accepted.
const MAX_NAME: usize = 128;

/// A change, asked for in the UI and confirmed there before it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    HerdrEnable {
        id: String,
        enabled: bool,
    },
    HerdrInstall {
        spec: String,
    },
    HerdrUninstall {
        id: String,
    },
    /// Updates one plugin installed from GitHub to its latest version.
    HerdrUpdate {
        id: String,
    },
    /// Updates every plugin installed from GitHub.
    HerdrUpdateAll,
    ClaudeEnable {
        id: String,
        enabled: bool,
    },
    ClaudeInstall {
        id: String,
    },
    ClaudeUninstall {
        id: String,
    },
    /// Updates one plugin to its latest version; Claude Code applies it on restart.
    ClaudeUpdate {
        id: String,
    },
    /// Updates every installed plugin but those synced from claude.ai, one
    /// after another, stopping at the first that fails.
    ClaudeUpdateAll,
    McpRemove {
        name: String,
    },
}

/// Runs `op`. Blocks on the tool's command, so call it from a worker.
pub(crate) fn apply(op: &Op) -> Result<(), Error> {
    match op {
        Op::HerdrEnable { id, enabled } => {
            cli::run("herdr", &["plugin", toggle(*enabled), safe_id(id)?]).map(drop)
        }
        Op::HerdrInstall { spec } => cli::run(
            "herdr",
            &["plugin", "install", "--yes", validate_install(spec)?],
        )
        .map(drop),
        Op::HerdrUninstall { id } => {
            cli::run("herdr", &["plugin", "uninstall", safe_id(id)?]).map(drop)
        }
        Op::HerdrUpdate { id } => {
            cli::run("herdr", &["plugin", "update", "--yes", safe_id(id)?]).map(drop)
        }
        Op::HerdrUpdateAll => cli::run("herdr", &["plugin", "update", "--yes"]).map(drop),
        Op::ClaudeUpdate { id } => {
            cli::run("claude", &["plugin", "update", safe_id(id)?]).map(drop)
        }
        Op::ClaudeUpdateAll => {
            let installed = cli::run("claude", &["plugin", "list", "--json"])?;
            let plugins = super::parse_claude_plugins(&installed);
            for plugin in plugins
                .iter()
                .filter(|plugin| crate::dependencies::updatable(&plugin.id))
            {
                cli::run("claude", &["plugin", "update", safe_id(&plugin.id)?])?;
            }
            Ok(())
        }
        Op::ClaudeEnable { id, enabled } => {
            cli::run("claude", &["plugin", toggle(*enabled), safe_id(id)?]).map(drop)
        }
        Op::ClaudeInstall { id } => {
            cli::run("claude", &["plugin", "install", safe_id(id)?]).map(drop)
        }
        Op::ClaudeUninstall { id } => {
            cli::run("claude", &["plugin", "uninstall", safe_id(id)?]).map(drop)
        }
        Op::McpRemove { name } => {
            cli::run("claude", &["mcp", "remove", safe_name(name)?]).map(drop)
        }
    }
}

fn toggle(enabled: bool) -> &'static str {
    if enabled { "enable" } else { "disable" }
}

/// Checks a GitHub install spec: `owner/repo` or `owner/repo/subdir`.
pub(crate) fn validate_install(spec: &str) -> Result<&str, Error> {
    let spec = spec.trim();
    let parts: Vec<&str> = spec.split('/').collect();
    let good = (2..=3).contains(&parts.len()) && parts.iter().all(|part| plain(part));
    if good && spec.len() <= MAX_NAME {
        Ok(spec)
    } else {
        Err(Error::BadName(spec.to_owned()))
    }
}

/// A plugin id, such as `annotate` or `name@marketplace`.
fn safe_id(id: &str) -> Result<&str, Error> {
    let marketplace = id.matches('@').count() <= 1;
    let rest: String = id.chars().filter(|c| *c != '@').collect();
    if marketplace && id.len() <= MAX_NAME && plain(&rest) {
        Ok(id)
    } else {
        Err(Error::BadName(id.to_owned()))
    }
}

/// An MCP server name, which may contain spaces, such as `claude.ai Linear`.
fn safe_name(name: &str) -> Result<&str, Error> {
    let ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '));
    if ok {
        Ok(name)
    } else {
        Err(Error::BadName(name.to_owned()))
    }
}

/// Letters, digits, dot, dash, and underscore; not empty, not leading with a dash.
fn plain(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}
