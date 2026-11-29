//! Herdr and the Claude Code plugins, checked when the app opens. A newer
//! Herdr is offered in a dialog the user confirms. The checks run on a
//! background task, and the dialog's actions run `herdr update` and
//! `claude plugin update` after a click, or at launch when `[updates] herdr`
//! or `extensions`, both on by default, ask for it.
use crate::process::{self, Output};
use serde::Deserialize;
use std::{
    ffi::OsString,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

pub(crate) mod tools;

pub(crate) use tools::{Missing, Need};

#[cfg(test)]
mod tests;

const LATEST_URL: &str = "https://herdr.dev/latest.json";
const TIMEOUT: Duration = Duration::from_secs(10);
/// How long a quick question (`--version`, a plugin list) may take.
const ASK_WITHIN: Duration = Duration::from_secs(20);
/// How long `herdr update` or `herdr plugin update` may take: downloads.
const HERDR_WITHIN: Duration = Duration::from_secs(5 * 60);
/// How long one `claude plugin update` may take.
const PLUGIN_WITHIN: Duration = Duration::from_secs(2 * 60);
/// How long a whole round of plugin updates may take, so a dead network
/// cannot keep the dialog busy for an hour.
const PLUGINS_WITHIN: Duration = Duration::from_secs(15 * 60);
/// Plugins in a row that may time out before the rest are skipped: the
/// network or the marketplace is down, not one plugin.
const TIMEOUTS_IN_A_ROW: usize = 2;
/// The most output kept from one command; a plugin list is about 20 KiB.
const MAX_OUTPUT: usize = 256 * 1024;
/// Plugins named in a failure message before the rest are counted.
const MAX_LISTED: usize = 5;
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

/// Where a round of updates is, for the dialog: the step running, and for a
/// counted step (the Claude plugins) how many are done of how many.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Steps {
    pub(crate) current: String,
    pub(crate) done: usize,
    pub(crate) total: usize,
}

fn report(steps: &Mutex<Steps>, next: Steps) {
    *steps.lock().unwrap_or_else(PoisonError::into_inner) = next;
}

/// What a round of updates covers, for the status bar chip's label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Round {
    /// Herdr itself, with or without the plugins after it.
    #[default]
    Herdr,
    /// Only the Herdr and Claude Code plugins.
    Plugins,
}

/// The dialog's state: what the check found and the last action's outcome.
#[derive(Default)]
pub(crate) struct Dialog {
    pub(crate) report: Option<Report>,
    pub(crate) busy: bool,
    /// What the running round covers.
    pub(crate) round: Round,
    pub(crate) message: Option<String>,
    /// Keeps the action running while the dialog is open.
    pub(crate) task: Option<gpui::Task<()>>,
    /// An install waiting for the daemon to open its terminal.
    pub(crate) pending: Option<Pending>,
    /// What the running action is doing, written by its thread.
    pub(crate) steps: std::sync::Arc<Mutex<Steps>>,
}

/// A workspace requested for an install, and what to type into it.
pub(crate) struct Pending {
    pub(crate) request: String,
    pub(crate) boot: String,
    pub(crate) command: String,
    /// When it was asked for: an answer that never comes (another request
    /// took the reply's place) must not keep the dialog busy for good.
    pub(crate) since: Instant,
}

/// How long an install waits for the daemon's workspace before giving up.
const PENDING_WITHIN: Duration = Duration::from_secs(30);

impl Pending {
    /// Whether the answer can no longer come: the daemon restarted or is
    /// gone (`boot` is the one connected now), or it has been too long.
    pub(crate) fn abandoned(&self, boot: Option<&str>, now: Instant) -> bool {
        boot != Some(self.boot.as_str()) || now.duration_since(self.since) >= PENDING_WITHIN
    }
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
    #[error("{command} did not finish in time")]
    TimedOut { command: &'static str },
    #[error("{command} printed more than OFA reads")]
    TooMuchOutput { command: &'static str },
    #[error("{first}; {second}")]
    Both {
        first: Box<Error>,
        second: Box<Error>,
    },
    #[error("the update stopped unexpectedly")]
    Stopped,
    #[error("{updated} of {total} plugins updated; not updated: {failed}")]
    Plugins {
        updated: usize,
        total: usize,
        /// Each plugin that was not updated and why, for the dialog.
        failed: String,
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
pub(crate) fn update_herdr(steps: &Mutex<Steps>) -> Result<()> {
    report(
        steps,
        Steps {
            current: "Herdr".into(),
            ..Steps::default()
        },
    );
    run(
        Program::Herdr,
        Purpose::Update,
        "herdr update",
        &["update"],
        HERDR_WITHIN,
    )
    .map(drop)
}

/// Updates every installed Herdr plugin. Without a terminal, Herdr refuses
/// unless `--yes` stands in for the prompt the user already answered by
/// clicking or by leaving `[updates] extensions` on.
pub(crate) fn update_herdr_plugins(steps: &Mutex<Steps>) -> Result<()> {
    report(
        steps,
        Steps {
            current: crate::i18n::tr("Herdr plugins").into(),
            ..Steps::default()
        },
    );
    run(
        Program::Herdr,
        Purpose::Update,
        "herdr plugin update",
        &["plugin", "update", "--yes"],
        HERDR_WITHIN,
    )
    .map(drop)
}

/// Updates each plugin in turn. One that fails does not stop the others;
/// a missing `claude`, two timeouts in a row, or the round's time running
/// out does, and the error says what was and was not updated.
pub(crate) fn update_plugins(ids: &[String], steps: &Mutex<Steps>) -> Result<()> {
    let step = |done, total, id: &str| {
        report(
            steps,
            Steps {
                current: id.to_owned(),
                done,
                total,
            },
        );
    };
    update_each(ids, Instant::now() + PLUGINS_WITHIN, step, |id| {
        run(
            Program::Claude,
            Purpose::Update,
            "claude plugin update",
            &["plugin", "update", id],
            PLUGIN_WITHIN,
        )
        .map(drop)
    })
}

/// [`update_plugins`] with the update itself passed in, so the stopping
/// rules are tested without running anything.
fn update_each(
    ids: &[String],
    until: Instant,
    mut step: impl FnMut(usize, usize, &str),
    mut update: impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    let ids: Vec<&str> = ids
        .iter()
        .map(String::as_str)
        .filter(|id| updatable(id))
        .collect();
    let mut failed = Vec::new();
    let (mut updated, mut tried, mut timeouts) = (0, 0, 0);
    for id in &ids {
        if Instant::now() >= until || timeouts >= TIMEOUTS_IN_A_ROW {
            break;
        }
        step(tried, ids.len(), id);
        tried += 1;
        match update(id) {
            Ok(()) => {
                updated += 1;
                timeouts = 0;
            }
            // Without the program nothing else can succeed either.
            Err(error @ Error::Spawn { .. }) => return Err(error),
            Err(Error::TimedOut { .. }) => {
                timeouts += 1;
                failed.push(format!("{id} (timed out)"));
            }
            Err(error) => {
                timeouts = 0;
                failed.push(format!("{id} ({error})"));
            }
        }
    }
    let skipped = ids.len() - tried;
    if failed.is_empty() && skipped == 0 {
        return Ok(());
    }
    let unlisted = failed.len().saturating_sub(MAX_LISTED);
    failed.truncate(MAX_LISTED);
    if unlisted > 0 {
        failed.push(format!("{unlisted} more failed"));
    }
    if skipped > 0 {
        failed.push(format!("{skipped} more, skipped"));
    }
    Err(Error::Plugins {
        updated,
        total: ids.len(),
        failed: failed.join(", "),
    })
}

/// Both steps' outcomes: either failure, or both together.
pub(crate) fn both(first: Result<()>, second: Result<()>) -> Result<()> {
    match (first, second) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Err(first), Err(second)) => Err(Error::Both {
            first: Box::new(first),
            second: Box::new(second),
        }),
    }
}

/// Plugins synced from a claude.ai account have no marketplace, so
/// `claude plugin update` always refuses them.
pub(crate) fn updatable(id: &str) -> bool {
    !id.ends_with("@synced")
}

fn herdr_version() -> Result<String> {
    let output = run(
        Program::Herdr,
        Purpose::Ask,
        "herdr --version",
        &["--version"],
        ASK_WITHIN,
    )?;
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
    let output = run(
        Program::Claude,
        Purpose::Ask,
        "claude plugin list",
        &["plugin", "list", "--json"],
        ASK_WITHIN,
    )?;
    let plugins: Vec<Plugin> = serde_json::from_slice(&output.stdout).map_err(Error::PluginList)?;
    Ok(plugins.into_iter().map(|plugin| plugin.id).collect())
}

/// The programs the dialog runs.
#[derive(Clone, Copy)]
enum Program {
    Claude,
    Herdr,
}

impl Program {
    /// Herdr is the binary the app starts its daemon with, so the version
    /// compared and the one updated are the daemon's own.
    fn path(self) -> OsString {
        match self {
            Self::Claude => "claude".into(),
            Self::Herdr => crate::daemon::executable().into_os_string(),
        }
    }
}

/// Why a command runs, which decides what counts as success.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// Its output is read, so all of it must arrive.
    Ask,
    /// Only how it ended matters: an updater that restarted a plugin daemon
    /// leaves it holding the output, yet succeeded.
    Update,
}

/// Runs `program` with the login shell's environment, waiting at most
/// `within`. A command that finished well but left a program holding its
/// output, as an updater that restarts a plugin daemon does, succeeded.
fn run(
    program: Program,
    purpose: Purpose,
    command: &'static str,
    args: &[&str],
    within: Duration,
) -> Result<Output> {
    let ran = process::run_bounded(
        program.path(),
        args,
        crate::login_env::vars(),
        "",
        within,
        MAX_OUTPUT,
    );
    let output = match ran {
        Ok(output) => output,
        Err(process::Error::Held { status }) if status.success() && purpose == Purpose::Update => {
            return Ok(Output {
                stdout: Vec::new(),
                stderr: Vec::new(),
                status,
                truncated: false,
            });
        }
        Err(process::Error::Held { .. }) => {
            return Err(Error::Failed {
                command,
                detail: "failed, and left a program holding its output".into(),
            });
        }
        Err(process::Error::Spawn(source)) => return Err(Error::Spawn { command, source }),
        Err(process::Error::TimedOut) => return Err(Error::TimedOut { command }),
    };
    if output.truncated && purpose == Purpose::Ask {
        return Err(Error::TooMuchOutput { command });
    }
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
