//! A finished scan as data for the command line: the groups and lines the
//! drawer shows, with stable keys instead of its translated text. Built once
//! when the scan ends, from the same report the drawer's lines come from, and
//! bounded: a group keeps its first [`MAX_LINES`] lines and the totals of all
//! of them, so a reply always fits the control socket.
use super::{
    CacheSize, Docker, DockerItems, Kept, Kind as CacheKind, Report, Target, Unavailable,
    WorktreeState,
};
use crate::merged_cleanup::Skip;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The most lines one group lists.
pub(crate) const MAX_LINES: usize = 50;
/// The longest path, name, or detail kept, in characters.
const MAX_TEXT: usize = 200;

/// Whether a pane is in `path` or below it. Components, not a string prefix,
/// so `/a/app` does not contain `/a/app-2`.
pub(crate) fn inside(open: &[PathBuf], path: &Path) -> bool {
    open.iter().any(|cwd| cwd.starts_with(path))
}

/// `text` cut to the longest text a reply carries.
pub(crate) fn clip(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect()
}

/// A size; `exact` is false for a lower bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Size {
    pub bytes: u64,
    pub exact: bool,
}

impl From<CacheSize> for Size {
    fn from(size: CacheSize) -> Self {
        Self {
            bytes: size.bytes(),
            exact: matches!(size, CacheSize::Exact(_)),
        }
    }
}

/// What a group could free. `at_least` when a size it counts is only a lower
/// bound or unknown, or the group could not be read in full.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Total {
    pub at_least: bool,
    pub bytes: u64,
}

impl Total {
    fn add(&mut self, size: Option<CacheSize>) {
        let Some(size) = size else {
            self.at_least = true;
            return;
        };
        self.bytes = self.bytes.saturating_add(size.bytes());
        self.at_least |= matches!(size, CacheSize::AtLeast(_));
    }

    fn add_bytes(&mut self, bytes: Option<u64>) {
        self.add(bytes.map(CacheSize::Exact));
    }
}

/// Why a merged worktree is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum KeptBecause {
    AgentBusy,
    ArchiveScript,
    CheckFailed,
    Dirty,
    HeadMoved,
    IgnoredFiles,
}

impl From<Kept> for KeptBecause {
    fn from(kept: Kept) -> Self {
        match kept {
            Kept::CheckFailed => Self::CheckFailed,
            Kept::Skip(Skip::AgentBusy) => Self::AgentBusy,
            Kept::Skip(Skip::ArchiveScript) => Self::ArchiveScript,
            Kept::Skip(Skip::Dirty) => Self::Dirty,
            Kept::Skip(Skip::HeadMoved) => Self::HeadMoved,
            Kept::Skip(Skip::IgnoredFiles) => Self::IgnoredFiles,
        }
    }
}

/// Where a workspace's worktree stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Verdict {
    Kept,
    /// Its pull request was never looked up, so it is unknown whether it
    /// merged: not the same as nothing to clean.
    NoPrData,
    Removable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum WorktreeLine {
    /// A Herdr workspace on a linked worktree.
    Workspace {
        focused: bool,
        kept: Option<KeptBecause>,
        name: String,
        number: Option<u64>,
        open: bool,
        path: Option<String>,
        size: Option<Size>,
        verdict: Verdict,
    },
    /// A linked worktree no Herdr workspace is on; listed only.
    Unmanaged {
        branch: Option<String>,
        locked: bool,
        open: bool,
        path: String,
        /// Git would prune its metadata, since its folder is gone.
        prunable: bool,
        size: Option<Size>,
    },
    /// Stale Git entries `git worktree prune` would drop.
    Prune { entries: usize, repo: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CacheLine {
    pub kind: CacheKind,
    pub open: bool,
    pub path: String,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum DockerLine {
    BuildCache {
        size: Size,
    },
    Container {
        age_seconds: Option<u64>,
        name: String,
        project: Option<String>,
    },
    Image {
        id: String,
        size: Option<Size>,
    },
    Volume {
        name: String,
        size: Option<Size>,
    },
}

/// One group: its first lines, and what all of them add up to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Group<T> {
    /// How many lines there are before the cap.
    pub count: usize,
    /// Something in the group could not be read in full.
    pub incomplete: bool,
    pub lines: Vec<T>,
    /// `None` when nothing is counted, such as Docker on another machine.
    pub total: Option<Total>,
    /// `count` is more than `lines` holds.
    pub truncated: bool,
}

impl<T> Group<T> {
    fn new(mut lines: Vec<T>, total: Option<Total>, incomplete: bool) -> Self {
        let count = lines.len();
        lines.truncate(MAX_LINES);
        Self {
            count,
            incomplete,
            lines,
            total,
            truncated: count > MAX_LINES,
        }
    }
}

/// Which Docker the scan could ask.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "availability", rename_all = "snake_case")]
pub(crate) enum Availability {
    Local { host: String },
    NotInstalled,
    NotResponding { detail: String },
    Remote { host: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DockerGroup {
    #[serde(flatten)]
    pub availability: Availability,
    #[serde(flatten)]
    pub group: Group<DockerLine>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Overview {
    pub caches: Group<CacheLine>,
    pub docker: DockerGroup,
    /// The scan offered nothing to remove.
    pub nothing_to_clean: bool,
    pub worktrees: Group<WorktreeLine>,
}

impl Overview {
    /// `open` holds the directories panes are in, as the drawer's lines use.
    pub(crate) fn new(report: &Report, open: &[PathBuf]) -> Self {
        Self {
            caches: caches(report, open),
            docker: docker(report),
            nothing_to_clean: report.items().is_empty(),
            worktrees: worktrees(report, open),
        }
    }
}

fn worktrees(report: &Report, open: &[PathBuf]) -> Group<WorktreeLine> {
    let found = &report.worktrees;
    let mut total = Total::default();
    let mut workspaces = Vec::new();
    for tree in &found.workspaces {
        let (verdict, kept) = match tree.state {
            WorktreeState::Removable => {
                total.add(tree.size);
                (Verdict::Removable, None)
            }
            WorktreeState::Kept(kept) => (Verdict::Kept, Some(kept.into())),
            WorktreeState::NoPrData => {
                // Whether it merged is unknown, so more may be freeable.
                total.at_least = true;
                (Verdict::NoPrData, None)
            }
        };
        workspaces.push(WorktreeLine::Workspace {
            focused: tree.focused,
            kept,
            name: clip(&tree.label),
            number: tree.number,
            open: tree.focused || tree.path.as_deref().is_some_and(|p| inside(open, p)),
            path: tree
                .path
                .as_deref()
                .map(|path| clip(&path.to_string_lossy())),
            size: tree.size.map(Size::from),
            verdict,
        });
    }
    // What can be removed first, so the cap never hides it.
    workspaces.sort_by_key(|line| {
        !matches!(
            line,
            WorktreeLine::Workspace {
                verdict: Verdict::Removable,
                ..
            }
        )
    });
    let mut lines = workspaces;
    lines.extend(found.unmanaged.iter().map(|tree| WorktreeLine::Unmanaged {
        branch: tree.branch.as_deref().map(clip),
        locked: tree.locked,
        open: inside(open, Path::new(&tree.path)),
        path: clip(&tree.path),
        prunable: tree.prunable.is_some(),
        size: tree.size.map(Size::from),
    }));
    lines.extend(found.prune.iter().map(|prune| WorktreeLine::Prune {
        entries: prune.entries.len(),
        repo: clip(&prune.repo),
    }));
    let incomplete = !found.failed.is_empty();
    total.at_least |= incomplete;
    Group::new(lines, Some(total), incomplete)
}

fn caches(report: &Report, open: &[PathBuf]) -> Group<CacheLine> {
    let found = &report.caches;
    let mut total = Total::default();
    let lines = found
        .found
        .iter()
        .map(|cache| {
            total.add(Some(cache.size));
            CacheLine {
                kind: cache.kind,
                open: inside(open, &cache.root),
                path: clip(&cache.path.to_string_lossy()),
                size: cache.size.into(),
            }
        })
        .collect();
    let incomplete = !found.incomplete.is_empty() || !found.failed.is_empty();
    total.at_least |= incomplete;
    Group::new(lines, Some(total), incomplete)
}

fn docker_lines(found: &DockerItems) -> (Vec<DockerLine>, Total) {
    let mut total = Total::default();
    let exact = |bytes: u64| Size { bytes, exact: true };
    let mut lines = Vec::new();
    for image in &found.images {
        total.add_bytes(image.size);
        lines.push(DockerLine::Image {
            id: clip(&image.id),
            size: image.size.map(exact),
        });
    }
    for container in &found.containers {
        lines.push(DockerLine::Container {
            age_seconds: container.age.map(|age| age.as_secs()),
            name: clip(&container.name),
            project: container.project.as_deref().map(clip),
        });
    }
    for volume in &found.volumes {
        total.add_bytes(volume.size);
        lines.push(DockerLine::Volume {
            name: clip(&volume.name),
            size: volume.size.map(exact),
        });
    }
    if let Some(bytes) = found.build_cache {
        total.add_bytes(Some(bytes));
        lines.push(DockerLine::BuildCache { size: exact(bytes) });
    }
    (lines, total)
}

fn docker(report: &Report) -> DockerGroup {
    let (availability, group) = match &report.docker {
        Docker::Local { host, items } => {
            let (lines, mut total) = docker_lines(items);
            let incomplete = !items.failed.is_empty();
            total.at_least |= incomplete;
            (
                Availability::Local { host: clip(host) },
                Group::new(lines, Some(total), incomplete),
            )
        }
        Docker::Remote { host } => (
            Availability::Remote { host: clip(host) },
            Group::new(Vec::new(), None, false),
        ),
        Docker::Unavailable(Unavailable::NotInstalled) => (
            Availability::NotInstalled,
            Group::new(Vec::new(), None, false),
        ),
        Docker::Unavailable(Unavailable::NotResponding(detail)) => (
            Availability::NotResponding {
                detail: detail.chars().take(200).collect(),
            },
            Group::new(Vec::new(), None, false),
        ),
    };
    DockerGroup {
        availability,
        group,
    }
}

/// What a removable item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ItemKind {
    BuildCache,
    Cache,
    Container,
    Image,
    Prune,
    Volume,
    Workspace,
}

/// One removable item, named by its kind and the name its group shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ItemRef {
    pub kind: ItemKind,
    pub name: String,
}

impl From<&Target> for ItemRef {
    fn from(target: &Target) -> Self {
        let (kind, name) = match target {
            Target::BuildCache { .. } => (ItemKind::BuildCache, String::new()),
            Target::Cache(cache) => (ItemKind::Cache, cache.path.to_string_lossy().into_owned()),
            Target::Container { container, .. } => (ItemKind::Container, container.name.clone()),
            Target::Image { image, .. } => (ItemKind::Image, image.id.clone()),
            Target::Prune(prune) => (ItemKind::Prune, prune.repo.clone()),
            Target::Volume { volume, .. } => (ItemKind::Volume, volume.name.clone()),
            Target::Workspace(tree) => (ItemKind::Workspace, tree.label.clone()),
        };
        Self {
            kind,
            name: clip(&name),
        }
    }
}
