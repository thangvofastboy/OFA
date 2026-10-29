//! What a routine's dispatch dialog starts with, the workspace and item it
//! names, and the hand-off from the window that opens a routine to the
//! orchestrator view that shows its dialog.
use crate::{
    company::{Company, Member, RepoRef, RepoRule, Routine},
    orchestrator::{Item, Run},
    teleport::AgentKind,
};
use gpui::{App, Global};
use herdr_client::{ConnectTarget, protocol::ClientShellWorkspace};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// A routine's choices for the dispatch dialog: the routine's own, else
/// its member's; or a member's own, when work is given to them from the
/// company's activity chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Prefill {
    pub(crate) company: String,
    /// The member the run works as, by id.
    pub(crate) member: Option<String>,
    /// The routine it comes from; none when a member is given work by hand.
    pub(crate) routine: Option<String>,
    /// The item it works on, when the routine names one.
    pub(crate) issue: Option<ItemQuery>,
    /// Appended to the item's prompt as extra instructions.
    pub(crate) prompt: String,
    pub(crate) kind: Option<AgentKind>,
    pub(crate) model: Option<String>,
    pub(crate) persona: Option<&'static str>,
    /// A host ID or label to start on.
    pub(crate) host: Option<String>,
}

impl Prefill {
    pub(crate) fn new(company: &Company, routine: &Routine) -> Self {
        let template = &routine.template;
        let member = template.member.as_deref().and_then(|id| company.member(id));
        Self {
            company: company.slug.clone(),
            member: member.map(|member| member.id.clone()),
            routine: Some(routine.name.clone()),
            issue: template.issue.as_deref().and_then(ItemQuery::parse),
            prompt: template.prompt.clone(),
            kind: template.kind.or(member.and_then(|member| member.kind)),
            model: template
                .model
                .clone()
                .or_else(|| member.and_then(|member| member.model.clone())),
            persona: template
                .persona
                .or(member.and_then(|member| member.persona)),
            host: template
                .host
                .clone()
                .or_else(|| member.and_then(|member| member.host.clone())),
        }
    }

    /// Work given to `member` by hand: their agent, model, persona and
    /// host, on an item the user picks.
    pub(crate) fn for_member(company: &Company, member: &Member) -> Self {
        Self {
            company: company.slug.clone(),
            member: Some(member.id.clone()),
            routine: None,
            issue: None,
            prompt: String::new(),
            kind: member.kind,
            model: member.model.clone(),
            persona: member.persona,
            host: member.host.clone(),
        }
    }
}

/// Which item a routine works on, as its `issue` names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ItemQuery {
    /// `#123`, `123`, or an id such as `ENG-12`: that item.
    Identifier(String),
    /// `label:NAME`: the oldest open issue with that label and no run.
    Label(String),
    /// Anything else: the oldest open issue whose title holds every word
    /// and has no run.
    Words(Vec<String>),
}

impl ItemQuery {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if let Some(label) = text.strip_prefix("label:") {
            let label = label.trim();
            return (!label.is_empty()).then(|| Self::Label(label.to_owned()));
        }
        let number = text.strip_prefix('#').unwrap_or(text);
        if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
            return Some(Self::Identifier(format!("#{number}")));
        }
        if !text.contains(char::is_whitespace)
            && text.contains('-')
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        {
            return Some(Self::Identifier(text.to_owned()));
        }
        Some(Self::Words(
            text.split_whitespace().map(str::to_lowercase).collect(),
        ))
    }

    /// The item it names among `items`. A label or words pick the oldest
    /// open issue that matches and no run works on yet.
    pub(crate) fn pick<'a>(&self, items: &'a [Item], runs: &[Run]) -> Option<&'a Item> {
        if let Self::Identifier(identifier) = self {
            return items
                .iter()
                .find(|item| item.identifier.eq_ignore_ascii_case(identifier));
        }
        items
            .iter()
            .filter(|item| item.pull_request.is_none() && open(item))
            .filter(|item| {
                let key = item.key.canonical();
                !runs.iter().any(|run| run.item_key == key)
            })
            .filter(|item| match self {
                Self::Label(label) => item
                    .labels
                    .iter()
                    .any(|found| found.eq_ignore_ascii_case(label)),
                Self::Words(words) => {
                    let title = item.title.to_lowercase();
                    words.iter().all(|word| title.contains(word.as_str()))
                }
                Self::Identifier(_) => false,
            })
            .min_by_key(|item| (item.priority.unwrap_or(i64::MAX), item.created_at))
    }
}

impl std::fmt::Display for ItemQuery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Identifier(identifier) => f.write_str(identifier),
            Self::Label(label) => write!(f, "label:{label}"),
            Self::Words(words) => f.write_str(&words.join(" ")),
        }
    }
}

fn open(item: &Item) -> bool {
    !["closed", "merged", "done", "unlisted"]
        .iter()
        .any(|state| item.state.eq_ignore_ascii_case(state))
}

/// The main checkout of a workspace's repository: its Git common
/// directory without `/.git`.
fn main_root(workspace: &ClientShellWorkspace) -> Option<&str> {
    let key = workspace.worktree.as_ref()?.key.trim_end_matches('/');
    Some(key.strip_suffix("/.git").unwrap_or(key))
}

/// The workspace showing the repository `repo` names, and its checkout: by
/// path, or, for a remote, by the repository's name. The focused one wins,
/// then a main checkout over a linked worktree.
pub(crate) fn workspace_for<'a>(
    repo: &str,
    workspaces: &'a [ClientShellWorkspace],
    home: Option<&Path>,
) -> Option<(&'a ClientShellWorkspace, String)> {
    let rule = RepoRule {
        path_or_remote: repo.trim().to_owned(),
        ..RepoRule::default()
    };
    let name = repo
        .trim()
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .map(|name| name.trim_end_matches(".git").to_lowercase())
        .filter(|name| !name.is_empty());
    let is_path = repo.trim().starts_with(['/', '~']);
    workspaces
        .iter()
        .filter_map(|workspace| {
            let root = main_root(workspace)?;
            let named = if is_path {
                rule.names(
                    &RepoRef {
                        path: Some(Path::new(root)),
                        remote: None,
                    },
                    home,
                )
            } else {
                Path::new(root)
                    .file_name()
                    .and_then(|found| found.to_str())
                    .is_some_and(|found| Some(found.to_lowercase()) == name)
            };
            named.then(|| (workspace, root.to_owned()))
        })
        .min_by_key(|(workspace, _)| {
            (
                !workspace.focused,
                workspace
                    .worktree
                    .as_ref()
                    .is_some_and(|tree| tree.is_linked_worktree),
            )
        })
}

/// How long a routine waits for its orchestrator view to appear.
const STAGED_FOR: Duration = Duration::from_secs(600);
/// Routines waiting at once; the oldest goes first.
const MAX_STAGED: usize = 8;

struct Entry {
    target: ConnectTarget,
    workspace: String,
    prefill: Prefill,
    at: Instant,
}

/// Routines on their way to the orchestrator view of a workspace, which may
/// only appear once the window has switched to it.
#[derive(Default)]
pub(crate) struct Staged {
    entries: Vec<Entry>,
}

impl Global for Staged {}

impl Staged {
    pub(crate) fn stage(target: ConnectTarget, workspace: String, prefill: Prefill, cx: &mut App) {
        let staged = cx.default_global::<Self>();
        staged
            .entries
            .retain(|entry| entry.target != target || entry.workspace != workspace);
        if staged.entries.len() >= MAX_STAGED {
            staged.entries.remove(0);
        }
        staged.entries.push(Entry {
            target,
            workspace,
            prefill,
            at: Instant::now(),
        });
    }

    /// The routine waiting for the view of `workspace` on `target`.
    pub(crate) fn take(target: &ConnectTarget, workspace: &str, cx: &mut App) -> Option<Prefill> {
        if !cx.has_global::<Self>() {
            return None;
        }
        let staged = cx.global_mut::<Self>();
        staged
            .entries
            .retain(|entry| entry.at.elapsed() < STAGED_FOR);
        let index = staged
            .entries
            .iter()
            .position(|entry| &entry.target == target && entry.workspace == workspace)?;
        Some(staged.entries.remove(index).prefill)
    }

    /// Whether any routine waits, so views are only asked when one does.
    pub(crate) fn any(cx: &App) -> bool {
        cx.try_global::<Self>()
            .is_some_and(|staged| !staged.entries.is_empty())
    }
}
