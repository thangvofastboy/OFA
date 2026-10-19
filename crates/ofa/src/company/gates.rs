//! Quality gates per company and repository (docs/multi-agent.md, phase 8):
//! whether a run's work must pass end-to-end tests and a code review, how
//! many fix rounds it gets, and how the external tools are reached.
//!
//! A company's `[gates]` table is the default; a repository's
//! `[repos."<path or remote>".gates]` overrides only the settings it names.
//! `checks`, `e2e` and `code_review` are either a switch or a table with `enabled`
//! and the gate's settings, since TOML cannot hold both under one key:
//!
//! ```toml
//! [gates]
//! max_rounds = 3
//! severity = "high"
//! code_review = true
//!
//! [gates.checks]
//! enabled = true
//! command = "cargo fmt --check && cargo test"   # run in the worktree by the shell
//!
//! [gates.e2e]
//! enabled = true
//! app_url = "http://localhost:3000"
//! env = ["OPENROUTER_API_KEY"]   # names only; values come from your environment
//! pinned_version = "0.4.2"
//! ```
use super::{
    Problem,
    fields::{Fields, Switch},
    model::{Company, RepoRule},
};
use crate::i18n::trk;
use toml_edit::TableLike;

/// The most fix rounds a gate may take.
pub(crate) const MAX_ROUNDS: u32 = 10;
/// Fix rounds when no table sets them.
pub(crate) const DEFAULT_ROUNDS: u32 = 3;
/// The most environment variable names one gate passes through.
const MAX_ENV: usize = 16;
/// The longest environment variable name.
const MAX_ENV_NAME: usize = 64;
/// The longest start command.
const MAX_COMMAND: usize = 1024;
/// Variables the gate runner sets itself, which a table may not pass.
const RESERVED_ENV: [&str; 3] = ["APP_URL", "CI", "E2E_TELEMETRY_DISABLED"];

/// How serious a review comment is, least first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Severity {
    Info,
    Low,
    Medium,
    #[default]
    High,
    Critical,
}

impl Severity {
    pub(crate) const ALL: [Self; 5] = [
        Self::Info,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::Critical,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    /// A word a company file may write.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|severity| severity.key() == text)
    }

    /// A severity as a reviewer reported it, read generously: the usual
    /// synonyms map onto the scale, and a word nobody knows is `Medium`.
    pub(crate) fn lenient(text: &str) -> Self {
        let word = text.trim().to_ascii_lowercase();
        Self::parse(&word).unwrap_or(match word.as_str() {
            "blocker" | "fatal" => Self::Critical,
            "error" | "major" | "severe" => Self::High,
            "minor" | "nit" | "trivial" => Self::Low,
            "note" | "suggestion" | "style" => Self::Info,
            _ => Self::Medium,
        })
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Info => trk("Info"),
            Self::Low => trk("Low"),
            Self::Medium => trk("Medium"),
            Self::High => trk("High"),
            Self::Critical => trk("Critical"),
        }
    }
}

/// How the code review gate reaches a model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ReviewMode {
    /// `ocr review` with an API key from the environment.
    #[default]
    Api,
    /// `ocr delegate`: a reviewer agent on a subscription writes the report.
    Delegate,
}

impl ReviewMode {
    pub(crate) const ALL: [Self; 2] = [Self::Api, Self::Delegate];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Delegate => "delegate",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.key() == text)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Api => trk("API key"),
            Self::Delegate => trk("Delegate to an agent"),
        }
    }
}

/// One `[gates]` table as written: every setting optional, so a
/// repository's table overrides only what it names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct GateTable {
    pub(crate) app_url: Option<String>,
    pub(crate) checks: Option<bool>,
    pub(crate) checks_command: Option<String>,
    pub(crate) code_review: Option<bool>,
    pub(crate) e2e: Option<bool>,
    pub(crate) e2e_env: Option<Vec<String>>,
    pub(crate) max_rounds: Option<u32>,
    pub(crate) pinned_version: Option<String>,
    pub(crate) ready_url: Option<String>,
    pub(crate) review_env: Option<Vec<String>>,
    pub(crate) review_mode: Option<ReviewMode>,
    pub(crate) severity: Option<Severity>,
    pub(crate) start_command: Option<String>,
}

/// The gates that apply in one repository, every setting resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Gates {
    pub(crate) checks: bool,
    /// The repository's own check command, run through the shell.
    pub(crate) checks_command: Option<String>,
    pub(crate) code_review: bool,
    pub(crate) e2e: bool,
    pub(crate) e2e_setup: E2eSetup,
    pub(crate) max_rounds: u32,
    /// Environment variable names `ocr` gets, with the user's values.
    pub(crate) review_env: Vec<String>,
    pub(crate) review_mode: ReviewMode,
    /// Review comments at or above it fail the gate.
    pub(crate) severity: Severity,
}

/// How the end-to-end gate reaches the application under test.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct E2eSetup {
    pub(crate) app_url: Option<String>,
    /// Environment variable names `e2e` gets, such as a model provider's
    /// key; the values come from the user's environment.
    pub(crate) env: Vec<String>,
    /// The `e2e` version the setup instructions install.
    pub(crate) pinned_version: Option<String>,
    /// What answers once `start_command` has the application up.
    pub(crate) ready_url: Option<String>,
    /// Starts the application in the worktree, for the run's duration.
    pub(crate) start_command: Option<String>,
}

impl Gates {
    /// Whether any gate is on.
    pub(crate) fn any(&self) -> bool {
        self.checks || self.e2e || self.code_review
    }
}

impl GateTable {
    /// Each setting this table names, else `base`'s.
    fn over(&self, base: &Self) -> Self {
        Self {
            app_url: self.app_url.clone().or_else(|| base.app_url.clone()),
            checks: self.checks.or(base.checks),
            checks_command: self
                .checks_command
                .clone()
                .or_else(|| base.checks_command.clone()),
            code_review: self.code_review.or(base.code_review),
            e2e: self.e2e.or(base.e2e),
            e2e_env: self.e2e_env.clone().or_else(|| base.e2e_env.clone()),
            max_rounds: self.max_rounds.or(base.max_rounds),
            pinned_version: self
                .pinned_version
                .clone()
                .or_else(|| base.pinned_version.clone()),
            ready_url: self.ready_url.clone().or_else(|| base.ready_url.clone()),
            review_env: self.review_env.clone().or_else(|| base.review_env.clone()),
            review_mode: self.review_mode.or(base.review_mode),
            severity: self.severity.or(base.severity),
            start_command: self
                .start_command
                .clone()
                .or_else(|| base.start_command.clone()),
        }
    }

    /// The settings, with defaults for those left out: both gates off.
    pub(crate) fn resolve(&self) -> Gates {
        Gates {
            checks: self.checks.unwrap_or(false),
            checks_command: self.checks_command.clone(),
            code_review: self.code_review.unwrap_or(false),
            e2e: self.e2e.unwrap_or(false),
            e2e_setup: E2eSetup {
                app_url: self.app_url.clone(),
                env: self.e2e_env.clone().unwrap_or_default(),
                pinned_version: self.pinned_version.clone(),
                ready_url: self.ready_url.clone(),
                start_command: self.start_command.clone(),
            },
            max_rounds: self.max_rounds.unwrap_or(DEFAULT_ROUNDS),
            review_env: self.review_env.clone().unwrap_or_default(),
            review_mode: self.review_mode.unwrap_or_default(),
            severity: self.severity.unwrap_or_default(),
        }
    }
}

/// The gates of `company` in the repository `rule` names, if any.
pub(crate) fn gates(company: &Company, rule: Option<&RepoRule>) -> Gates {
    match rule {
        Some(rule) => rule.gates.over(&company.gates).resolve(),
        None => company.gates.resolve(),
    }
}

/// Reads a `[gates]` table; `prefix` names it in problems.
pub(super) fn parse(table: &dyn TableLike, prefix: &str) -> Result<GateTable, Problem> {
    let mut fields = Fields::new(table, prefix);
    let mut gates = GateTable {
        max_rounds: match fields.count("max_rounds", MAX_ROUNDS)? {
            Some(0) => {
                return Err(Problem::Type {
                    field: fields.field("max_rounds"),
                    expected: "a whole number from 1 to 10",
                });
            }
            rounds => rounds,
        },
        severity: fields.choice(
            "severity",
            "info, low, medium, high, or critical",
            Severity::parse,
        )?,
        ..GateTable::default()
    };
    match fields.switch("e2e")? {
        None => {}
        Some(Switch::Flag(on)) => gates.e2e = Some(on),
        Some(Switch::Table(table)) => {
            let mut e2e = Fields::new(table, format!("{prefix}.e2e"));
            gates.e2e = e2e.flag("enabled")?;
            gates.app_url = url(&mut e2e, "app_url")?;
            gates.start_command = e2e.text_up_to("start_command", MAX_COMMAND)?;
            gates.ready_url = url(&mut e2e, "ready_url")?;
            gates.e2e_env = env(&mut e2e)?;
            gates.pinned_version = version(&mut e2e)?;
            e2e.finish()?;
        }
    }
    match fields.switch("checks")? {
        None => {}
        Some(Switch::Flag(on)) => gates.checks = Some(on),
        Some(Switch::Table(table)) => {
            let mut checks = Fields::new(table, format!("{prefix}.checks"));
            gates.checks = checks.flag("enabled")?;
            gates.checks_command = checks.text_up_to("command", MAX_COMMAND)?;
            checks.finish()?;
        }
    }
    match fields.switch("code_review")? {
        None => {}
        Some(Switch::Flag(on)) => gates.code_review = Some(on),
        Some(Switch::Table(table)) => {
            let mut review = Fields::new(table, format!("{prefix}.code_review"));
            gates.code_review = review.flag("enabled")?;
            gates.review_mode = review.choice("mode", "api or delegate", ReviewMode::parse)?;
            gates.review_env = env(&mut review)?;
            review.finish()?;
        }
    }
    fields.finish()?;
    Ok(gates)
}

/// An `http` or `https` address.
fn url(fields: &mut Fields<'_>, key: &'static str) -> Result<Option<String>, Problem> {
    let Some(text) = fields.text(key)? else {
        return Ok(None);
    };
    match url::Url::parse(&text) {
        Ok(parsed) if matches!(parsed.scheme(), "http" | "https") && parsed.has_host() => {
            Ok(Some(text))
        }
        _ => Err(Problem::UnknownValue {
            field: fields.field(key),
            value: text,
            expected: "an http or https address",
        }),
    }
}

/// Whether `name` is an environment variable name a gate may pass through.
pub(crate) fn valid_env_name(name: &str) -> bool {
    name.len() <= MAX_ENV_NAME
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !RESERVED_ENV.contains(&name)
}

fn env(fields: &mut Fields<'_>) -> Result<Option<Vec<String>>, Problem> {
    let Some(names) = fields.strings("env", MAX_ENV)? else {
        return Ok(None);
    };
    if let Some(bad) = names.iter().find(|name| !valid_env_name(name)) {
        return Err(Problem::UnknownValue {
            field: fields.field("env"),
            value: bad.clone(),
            expected: "environment variable names, such as OPENROUTER_API_KEY",
        });
    }
    Ok(Some(names))
}

/// Whether `text` could be a package version npm installs.
pub(crate) fn valid_version(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 32
        && text.starts_with(|c: char| c.is_ascii_digit())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
}

fn version(fields: &mut Fields<'_>) -> Result<Option<String>, Problem> {
    let Some(text) = fields.text("pinned_version")? else {
        return Ok(None);
    };
    if valid_version(&text) {
        Ok(Some(text))
    } else {
        Err(Problem::UnknownValue {
            field: fields.field("pinned_version"),
            value: text,
            expected: "a version such as 0.4.2",
        })
    }
}
