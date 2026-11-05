//! Herdr and the Claude Code plugins, checked when the app opens. A newer
//! Herdr is offered in a dialog the user confirms. The checks run on a
//! background task, and the dialog's actions run `herdr update` and
//! `claude plugin update` after a click, or at launch when `[updates] herdr`
//! or `extensions`, both on by default, ask for it.
use serde::Deserialize;
use std::{
    process::{Command, Output},
    time::Duration,
};

pub(crate) mod tools;

pub(crate) use tools::{Missing, Need};

#[cfg(test)]
mod tests;

const LATEST_URL: &str = "https://herdr.dev/latest.json";
const TIMEOUT: Duration = Duration::from_secs(10);
/// A failed command's output is shown in the dialog; this bounds it.
const DETAIL_LIMIT: usize = 240;

/// What the startup check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    /// Set only when Herdr has a release newer than the installed one.
    pub(crate) herdr: Option<HerdrUpdate>,
    /// Installed Claude Code plugins, by `name@marketplace` id.
    pub(crate) plugins: Vec<String>,
    /// Programs OFA works with that this machine does not have.
    pub(crate) missing: Vec<Missing>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HerdrUpdate {
    pub(crate) current: String,
    pub(crate) latest: String,
}

/// The dialog's state: what the check found and the last action's outcome.
#[derive(Default)]
pub(crate) struct Dialog {
    pub(crate) report: Option<Report>,
    pub(crate) busy: bool,
    pub(crate) message: Option<String>,
    /// Keeps the action running while the dialog is open.
    pub(crate) task: Option<gpui::Task<()>>,
    /// An install waiting for the daemon to open its terminal.
    pub(crate) pending: Option<Pending>,
}

/// A workspace requested for an install, and what to type into it.
pub(crate) struct Pending {
    pub(crate) request: String,
    pub(crate) boot: String,
    pub(crate) command: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not run {command}")]
    Spawn {
        command: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("{command} failed: {detail}")]
    Failed {
        command: &'static str,
        detail: String,
    },
    #[error("could not read the Herdr release list")]
    Release(#[source] ureq::Error),
    #[error("the Herdr release list is not in the expected form")]
    ReleaseFormat(#[source] serde_json::Error),
    #[error("could not read the Claude plugin list")]
    PluginList(#[source] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Deserialize)]
struct Latest {
    version: String,
}

#[derive(Deserialize)]
struct Plugin {
    id: String,
}

/// Looks for a newer Herdr and lists the installed plugins. A check that
/// cannot run (no network, no `claude`) contributes nothing, so the dialog
/// stays quiet rather than reporting an error at startup.
pub(crate) fn check() -> Report {
    let herdr = match (herdr_version(), latest_herdr()) {
        (Ok(current), Ok(latest)) if is_newer(&latest, &current) => {
            Some(HerdrUpdate { current, latest })
        }
        _ => None,
    };
    let plugins = installed_plugins().unwrap_or_default();
    // The login shell's PATH, as a terminal pane would see it; a window
    // opened from a desktop menu has a shorter one.
    let path = crate::login_env::path();
    let mut missing = path.as_deref().map(tools::missing).unwrap_or_default();
    let claude = path
        .as_deref()
        .is_some_and(|path| tools::on_path("claude", path));
    missing.extend(tools::missing_plugins(&plugins, claude));
    Report {
        herdr,
        plugins,
        missing,
    }
}

/// Installs the latest Herdr with its own updater.
pub(crate) fn update_herdr() -> Result<()> {
    run("herdr", &["update"]).map(drop)
}

/// Updates every installed Herdr plugin. Without a terminal, Herdr refuses
/// unless `--yes` stands in for the prompt the user already answered by
/// clicking or by leaving `[updates] extensions` on.
pub(crate) fn update_herdr_plugins() -> Result<()> {
    run("herdr", &["plugin", "update", "--yes"]).map(drop)
}

/// Updates each plugin in turn, stopping at the first failure.
pub(crate) fn update_plugins(ids: &[String]) -> Result<()> {
    for id in ids.iter().filter(|id| updatable(id)) {
        run("claude", &["plugin", "update", id])?;
    }
    Ok(())
}

/// Plugins synced from a claude.ai account have no marketplace, so
/// `claude plugin update` always refuses them.
pub(crate) fn updatable(id: &str) -> bool {
    !id.ends_with("@synced")
}

fn herdr_version() -> Result<String> {
    let output = run("herdr", &["--version"])?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.split_whitespace()
        .last()
        .map(str::to_owned)
        .ok_or_else(|| Error::Failed {
            command: "herdr --version",
            detail: "no version printed".into(),
        })
}

fn latest_herdr() -> Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    let mut response = agent.get(LATEST_URL).call().map_err(Error::Release)?;
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(Error::Release)?;
    let latest: Latest = serde_json::from_str(&text).map_err(Error::ReleaseFormat)?;
    Ok(latest.version)
}

fn installed_plugins() -> Result<Vec<String>> {
    let output = run("claude", &["plugin", "list", "--json"])?;
    let plugins: Vec<Plugin> = serde_json::from_slice(&output.stdout).map_err(Error::PluginList)?;
    Ok(plugins.into_iter().map(|plugin| plugin.id).collect())
}

fn run(command: &'static str, args: &[&str]) -> Result<Output> {
    let mut process = Command::new(command);
    process.args(args);
    crate::login_env::apply(&mut process);
    let output = process
        .output()
        .map_err(|source| Error::Spawn { command, source })?;
    if output.status.success() {
        return Ok(output);
    }
    Err(Error::Failed {
        command,
        detail: detail(&output),
    })
}

/// The last non-empty line of the error output, bounded for the dialog.
fn detail(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr);
    let line = text
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("exited without a message");
    line.chars().take(DETAIL_LIMIT).collect()
}

/// `major.minor.patch` as numbers, with a leading `v` allowed.
pub(crate) fn version_key(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().trim_start_matches('v').split('.');
    Some([
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next().unwrap_or("0").parse().ok()?,
    ])
}

/// Whether `latest` is a newer release than `current`; unreadable versions
/// are never newer, so a malformed feed offers nothing.
pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    matches!(
        (version_key(latest), version_key(current)),
        (Some(latest), Some(current)) if latest > current
    )
}
