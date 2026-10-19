//! A company as the app uses it: validated, with every name resolved to a
//! domain type. `load` builds it from `companies/<slug>.toml`; nothing here
//! reads or writes files.

use super::permissions::{Action, PermissionLevel, PermissionTable};
use crate::{i18n::trk, teleport::AgentKind};
use std::path::{Path, PathBuf};

/// The slug of the implicit company the app uses while none is configured.
pub(crate) const DEFAULT_SLUG: &str = "default";

/// One company: its repositories, roles, members, budgets, and the data
/// later phases act on (routines, autopilot).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Company {
    pub(crate) agents: Vec<Member>,
    /// The helper model that filters and classifies for the main agent.
    pub(crate) assistant: super::assistant::AssistantPolicy,
    pub(crate) autopilot: AutopilotPolicy,
    pub(crate) budgets: Budgets,
    /// The quality gates every repository has unless its rule overrides them.
    pub(crate) gates: super::gates::GateTable,
    pub(crate) github_account: Option<String>,
    pub(crate) goal: Option<String>,
    /// Safeguards every repository has unless its rule overrides them.
    pub(crate) guard: super::guard::GuardTable,
    /// Who takes over a run's work when its agent finishes.
    pub(crate) handoffs: Vec<Handoff>,
    /// True only for the implicit company, which no file backs.
    pub(crate) implicit: bool,
    pub(crate) name: String,
    pub(crate) permissions: PermissionTable,
    pub(crate) repos: Vec<RepoRule>,
    /// Whether a merge needs the run's review Approved first. Off unless
    /// the file turns it on, so merging works as it did before.
    pub(crate) review_gate: bool,
    pub(crate) roles: Vec<Role>,
    pub(crate) routines: Vec<Routine>,
    /// The file's stem, which names the company on the command line.
    pub(crate) slug: String,
}

/// An edge between two members: when `from`'s agent finishes a run, `to`
/// is proposed to review its branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Handoff {
    pub(crate) from: String,
    pub(crate) to: String,
}

/// A repository the company works in, by checkout path or remote.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RepoRule {
    /// Gate settings for this repository, over the company's.
    pub(crate) gates: super::gates::GateTable,
    pub(crate) goal: Option<String>,
    /// Safeguards for this repository, over the company's.
    pub(crate) guard: super::guard::GuardTable,
    /// The Jira project key (such as `ENG`) whose open issues the
    /// orchestrator lists for this repository, read with `JIRA_URL`,
    /// `JIRA_EMAIL` and `JIRA_API_TOKEN`.
    pub(crate) jira_project: Option<String>,
    /// The Linear team key (such as `ENG`) whose open issues the orchestrator
    /// lists for this repository, read with `LINEAR_API_KEY`.
    pub(crate) linear_team: Option<String>,
    /// As written: `~/src/shop`, `/abs/path`, `github.com/owner/repo`, or
    /// `owner/repo`.
    pub(crate) path_or_remote: String,
    pub(crate) permissions: PermissionTable,
    pub(crate) protected: Vec<BranchGlob>,
}

/// A branch pattern: `*` matches any run of characters but `/`, `**` any
/// run at all, `?` one character; [`crate::policy::glob_matches`] matches it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BranchGlob(pub(crate) String);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Role {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) permissions: Permissions,
}

/// What a member holding the role may do, whatever the matrix allows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Permissions {
    pub(crate) dispatch: bool,
    pub(crate) merge: bool,
    pub(crate) push: PushScope,
    pub(crate) review: bool,
    pub(crate) spend_cap_usd: Option<f64>,
}

/// Which branches a role may push.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PushScope {
    #[default]
    None,
    /// Any branch no protected glob matches.
    Unprotected,
    Any,
}

impl PushScope {
    pub(crate) const ALL: [Self; 3] = [Self::None, Self::Unprotected, Self::Any];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Unprotected => "unprotected",
            Self::Any => "any",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scope| scope.key() == text)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::None => trk("No push"),
            Self::Unprotected => trk("Unprotected"),
            Self::Any => trk("Any branch"),
        }
    }
}

/// An agent in the company's organization chart.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Member {
    pub(crate) host: Option<String>,
    pub(crate) id: String,
    pub(crate) kind: Option<AgentKind>,
    pub(crate) model: Option<String>,
    pub(crate) name: String,
    /// A bundled persona's id, checked against [`crate::personas`].
    pub(crate) persona: Option<&'static str>,
    pub(crate) reports_to: Option<String>,
    /// A role's id, checked to exist.
    pub(crate) role: String,
    /// Which AI, model, effort, skills, and Claude profile the agent runs
    /// with, by hand or picked for the work.
    pub(crate) tuning: super::tuning::Tuning,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Budgets {
    pub(crate) hard_usd: Option<f64>,
    pub(crate) per_run_hard_usd: Option<f64>,
    pub(crate) period: BudgetPeriod,
    pub(crate) soft_usd: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BudgetPeriod {
    Day,
    Week,
    #[default]
    Month,
}

impl BudgetPeriod {
    pub(crate) const ALL: [Self; 3] = [Self::Day, Self::Week, Self::Month];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|period| period.key() == text)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Day => trk("Day"),
            Self::Week => trk("Week"),
            Self::Month => trk("Month"),
        }
    }
}

/// A scheduled dispatch. When `cron` comes due the app offers the dispatch
/// dialog filled in from `template`; the user still confirms it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Routine {
    pub(crate) action: RoutineAction,
    pub(crate) catch_up: CatchUp,
    pub(crate) cron: crate::routines::Schedule,
    pub(crate) enabled: bool,
    pub(crate) name: String,
    pub(crate) template: DispatchTemplate,
}

/// What a routine does when it comes due.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RoutineAction {
    /// Offers its filled-in dispatch dialog.
    #[default]
    Dispatch,
    /// Shows the company's digest of the day instead; it dispatches nothing.
    Digest,
}

impl RoutineAction {
    const ALL: [Self; 2] = [Self::Dispatch, Self::Digest];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Dispatch => "dispatch",
            Self::Digest => "digest",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.key() == text)
    }
}

/// What a routine does about the times it came due while the app was closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CatchUp {
    /// Nothing: they are skipped.
    #[default]
    Skip,
    /// It comes due once when the app opens.
    Once,
}

impl CatchUp {
    pub(crate) const ALL: [Self; 2] = [Self::Skip, Self::Once];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::Once => "once",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|catch_up| catch_up.key() == text)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Skip => trk("Skip missed runs"),
            Self::Once => trk("Run once on open"),
        }
    }
}

/// What a routine's dispatch dialog starts with. Unset choices come from
/// `member`, then from the dialog's own defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DispatchTemplate {
    /// Another host to start on, by host ID or label.
    pub(crate) host: Option<String>,
    /// The item to work on: `#123`, `label:NAME`, or words its title holds.
    /// Without one, the user picks the item.
    pub(crate) issue: Option<String>,
    pub(crate) kind: Option<AgentKind>,
    /// A member's id, whose agent, model, persona, and host apply.
    pub(crate) member: Option<String>,
    pub(crate) model: Option<String>,
    /// A bundled persona's id, checked against [`crate::personas`].
    pub(crate) persona: Option<&'static str>,
    /// Instructions appended to the item's prompt.
    pub(crate) prompt: String,
    /// The repository, by checkout path or remote; the focused workspace's
    /// when unset.
    pub(crate) repo: Option<String>,
}

/// How the supervised autopilot plans. Whether it runs at all is the
/// company's mode, kept in the ledger by `crate::autopilot`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AutopilotPolicy {
    /// Whether it proposes merging approved runs.
    pub(crate) allow_merge: bool,
    pub(crate) max_concurrent: u32,
    pub(crate) merge_method: MergeMethod,
    /// An issue is ready with one of these labels; none means no issue is.
    pub(crate) ready_labels: Vec<String>,
    /// How long a rejected proposal stays away before it may come back.
    pub(crate) snooze_minutes: u32,
}

/// The longest a rejected proposal may be snoozed: a week.
pub(crate) const MAX_SNOOZE_MINUTES: u32 = 7 * 24 * 60;
/// The most agents the autopilot policy may allow at once.
pub(crate) const MAX_CONCURRENT: u32 = 32;

impl Default for AutopilotPolicy {
    fn default() -> Self {
        Self {
            allow_merge: false,
            max_concurrent: 2,
            merge_method: MergeMethod::default(),
            ready_labels: vec!["ready".to_owned()],
            snooze_minutes: 60,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MergeMethod {
    Merge,
    #[default]
    Squash,
    Rebase,
}

impl MergeMethod {
    pub(crate) const ALL: [Self; 3] = [Self::Merge, Self::Squash, Self::Rebase];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Squash => "squash",
            Self::Rebase => "rebase",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|method| method.key() == text)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Merge => trk("Merge commit"),
            Self::Squash => trk("Squash"),
            Self::Rebase => trk("Rebase"),
        }
    }
}

/// A repository as a caller knows it: its main checkout and its remote's
/// URL, either of which a [`RepoRule`] may name.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RepoRef<'a> {
    pub(crate) path: Option<&'a Path>,
    pub(crate) remote: Option<&'a str>,
}

impl Company {
    /// The company the app uses while none is configured: no repositories,
    /// roles, or members, and every action at its default level, so the app
    /// behaves as it did before companies existed.
    pub(crate) fn implicit() -> Self {
        Self {
            implicit: true,
            name: "Default".to_owned(),
            slug: DEFAULT_SLUG.to_owned(),
            ..Self::default()
        }
    }

    /// The name to show: the implicit company's in the interface language.
    pub(crate) fn display_name(&self) -> &str {
        if self.implicit {
            crate::i18n::tr("Default")
        } else {
            &self.name
        }
    }

    /// The first rule naming `repo`, by checkout path or by remote.
    pub(crate) fn repo_rule(&self, repo: &RepoRef<'_>, home: Option<&Path>) -> Option<&RepoRule> {
        self.repos.iter().find(|rule| rule.names(repo, home))
    }

    /// The goal a dispatch in `repo` carries: the repository's own, else the
    /// company's.
    pub(crate) fn goal_for(&self, repo: &RepoRef<'_>, home: Option<&Path>) -> Option<&str> {
        self.repo_rule(repo, home)
            .and_then(|rule| rule.goal.as_deref())
            .or(self.goal.as_deref())
            .filter(|goal| !goal.trim().is_empty())
    }

    pub(crate) fn role(&self, id: &str) -> Option<&Role> {
        self.roles.iter().find(|role| role.id == id)
    }

    pub(crate) fn member(&self, id: &str) -> Option<&Member> {
        self.agents.iter().find(|member| member.id == id)
    }

    pub(crate) fn routine(&self, name: &str) -> Option<&Routine> {
        self.routines.iter().find(|routine| routine.name == name)
    }
}

/// The level of `action` in `repo` for `company`: the repository's
/// override, else the company's table, else the action's default.
pub(crate) fn level(company: &Company, repo: Option<&RepoRule>, action: Action) -> PermissionLevel {
    repo.and_then(|rule| rule.permissions.get(action))
        .or_else(|| company.permissions.get(action))
        .unwrap_or_else(|| action.default_level())
}

impl RepoRule {
    /// Whether this rule names `repo`. A rule starting with `/` or `~` is a
    /// checkout path; anything else is a remote, compared without scheme,
    /// user, `.git`, or case, and `owner/repo` matches on any host.
    pub(crate) fn names(&self, repo: &RepoRef<'_>, home: Option<&Path>) -> bool {
        let written = self.path_or_remote.trim();
        if is_path(written) {
            let Some(rule) = expand(written, home) else {
                return false;
            };
            return repo
                .path
                .is_some_and(|path| trim_path(path) == trim_path(&rule));
        }
        let Some(remote) = repo.remote.map(normalize_remote) else {
            return false;
        };
        let rule = normalize_remote(written);
        if rule.is_empty() {
            return false;
        }
        remote == rule || (rule.matches('/').count() == 1 && remote.ends_with(&format!("/{rule}")))
    }
}

pub(crate) fn is_path(written: &str) -> bool {
    written.starts_with('/') || written.starts_with('~') || Path::new(written).is_absolute()
}

/// `~` and `~/...` under `home`; other paths as written.
pub(crate) fn expand(written: &str, home: Option<&Path>) -> Option<PathBuf> {
    match written.strip_prefix('~') {
        Some("") => home.map(Path::to_owned),
        Some(rest) => rest
            .strip_prefix('/')
            .and_then(|rest| home.map(|home| home.join(rest))),
        None => Some(PathBuf::from(written)),
    }
}

fn trim_path(path: &Path) -> PathBuf {
    path.components().collect()
}

/// `https://user@GitHub.com/Owner/Repo.git` and `git@github.com:owner/repo`
/// both as `github.com/owner/repo`.
pub(crate) fn normalize_remote(remote: &str) -> String {
    let mut text = remote.trim();
    if let Some((_, rest)) = text.split_once("://") {
        text = rest;
    }
    if let Some((user, rest)) = text.split_once('@')
        && !user.contains('/')
    {
        text = rest;
    }
    let text = text.trim_end_matches('/');
    let text = text.strip_suffix(".git").unwrap_or(text);
    // scp-like `host:owner/repo`, but not `host:22/owner/repo` style ports.
    let text = match text.split_once(':') {
        Some((host, rest)) if !host.contains('/') => {
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let rest = match rest[digits..].strip_prefix('/') {
                Some(path) if digits > 0 => path,
                _ => rest,
            };
            format!("{host}/{}", rest.trim_start_matches('/'))
        }
        _ => text.to_owned(),
    };
    text.to_lowercase()
}
