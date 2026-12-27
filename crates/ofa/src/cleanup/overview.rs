//! A finished scan as data for the command line: the groups and lines the
//! drawer shows, with stable keys instead of its translated text. Built once
//! when the scan ends, from the same report the drawer's lines come from, and
//! bounded: a group keeps its first [`MAX_LINES`] lines (caches, home and
//! system sorted largest first) and the totals of all of them, so a reply
//! always fits the control socket.
use super::docker::running::Why;
use super::system::{Absent, Part};
use super::{
    CacheSize, Docker, DockerItems, Kept, Kind as CacheKind, Report, Target, Unavailable,
    WorktreeState,
};
use crate::merged_cleanup::Skip;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The most lines one group lists.
pub(crate) const MAX_LINES: usize = 50;
/// The most lines the home or system group lists. With every other group
/// full, two more groups of [`MAX_LINES`] would pass the control socket's
/// bound.
pub(crate) const MAX_ENTRY_LINES: usize = 25;
/// The longest path, name, or detail kept, in characters.
const MAX_TEXT: usize = 200;

/// Whether a pane is in `path` or below it. Components, not a string prefix,
/// so `/a/app` does not contain `/a/app-2`.
pub(crate) fn inside(open: &[PathBuf], path: &Path) -> bool {
    open.iter().any(|cwd| cwd.starts_with(path))
}

/// Whether `target` counts as open in a terminal pane, given the panes'
/// directories in `open`: the one rule the drawer's lines, the phone and
/// the automatic runs share. Only checkouts, build artifacts and running
/// units' folders are ever open; every other target is not.
pub(crate) fn open_for(target: &Target, open: &[PathBuf]) -> bool {
    match target {
        Target::Cache(cache) => cache_open(cache, open),
        Target::Running { unit, .. } => running_open(unit, open),
        Target::Workspace(tree) => worktree_open(tree, open),
        // An SSH device's script never offers a folder a pane is in, and
        // checks again before it deletes.
        Target::BuildCache { .. }
        | Target::Container { .. }
        | Target::Home(_)
        | Target::Image { .. }
        | Target::Prune(_)
        | Target::Remote(_)
        | Target::System(_)
        | Target::Volume { .. } => false,
    }
}

/// A build artifact is open while a pane is anywhere in its project.
pub(crate) fn cache_open(cache: &super::caches::Cache, open: &[PathBuf]) -> bool {
    inside(open, &cache.root)
}

/// A running unit is open while a pane is in its folder, as the scan
/// resolved it.
pub(crate) fn running_open(unit: &super::RunningUnit, open: &[PathBuf]) -> bool {
    unit.folder
        .as_deref()
        .is_some_and(|folder| inside(open, folder))
}

/// A workspace's checkout is open while it is focused or a pane is in it.
pub(crate) fn worktree_open(tree: &super::worktrees::Worktree, open: &[PathBuf]) -> bool {
    tree.focused || tree.path.as_deref().is_some_and(|path| inside(open, path))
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
/// bound or unknown, or the group could not be read in full; `up_to` when
/// a size it counts is an upper bound a removal may not reach.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Total {
    pub at_least: bool,
    pub bytes: u64,
    /// Absent from an older app's reply, which never said so, and left out
    /// while false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub up_to: bool,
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
    /// No repository holds it; sent only when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outside_repo: bool,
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
    /// Running containers that look unused: a compose project or a lone
    /// container. A removal only stops them.
    Running {
        containers: usize,
        name: String,
        project: Option<String>,
        uptime_seconds: Option<u64>,
        why: Vec<RunningWhy>,
    },
    Volume {
        name: String,
        size: Option<Size>,
    },
}

/// Why running containers are offered to stop, in the drawer's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunningWhy {
    /// Its compose project's folder is gone.
    Orphaned,
    /// The OFA task whose worktree holds it has ended.
    TaskEnded,
    /// Quiet for the configured awake hours.
    Idle,
    /// Up for at least the configured days.
    LongRunning,
}

impl From<&Why> for RunningWhy {
    fn from(why: &Why) -> Self {
        match why {
            Why::Orphaned { .. } => Self::Orphaned,
            Why::TaskEnded => Self::TaskEnded,
            Why::Idle => Self::Idle,
            Why::LongRunning => Self::LongRunning,
        }
    }
}

/// One line of the home or system groups: what it is, the name that says
/// which, and its size when known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EntryLine {
    pub kind: ItemKind,
    pub name: String,
    pub size: Option<Size>,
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

/// An empty group that counts nothing. By hand: a derive would ask `T`
/// for a default it never needs.
impl<T> Default for Group<T> {
    fn default() -> Self {
        Self {
            count: 0,
            incomplete: false,
            lines: Vec::new(),
            total: None,
            truncated: false,
        }
    }
}

impl<T> Group<T> {
    fn new(lines: Vec<T>, total: Option<Total>, incomplete: bool) -> Self {
        Self::capped(lines, total, incomplete, MAX_LINES)
    }

    /// A group that keeps its first `cap` lines.
    fn capped(mut lines: Vec<T>, total: Option<Total>, incomplete: bool, cap: usize) -> Self {
        let count = lines.len();
        lines.truncate(cap);
        Self {
            count,
            incomplete,
            lines,
            total,
            truncated: count > cap,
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
    /// Caches, Trash and temp files in the user's own folders. An app
    /// before these groups sends none.
    #[serde(default)]
    pub home: Group<EntryLine>,
    /// The scan offered nothing to remove.
    pub nothing_to_clean: bool,
    /// What only the administrator can clean.
    #[serde(default)]
    pub system: Group<EntryLine>,
    /// Why a system group offers nothing: it cannot be used here, or its
    /// preview failed.
    #[serde(default)]
    pub system_notes: Vec<SystemNote>,
    pub worktrees: Group<WorktreeLine>,
}

impl Overview {
    /// An SSH device's scan, whose lines the command line does not list
    /// yet: only whether it offered anything, and that Docker was the
    /// device's.
    pub(crate) fn of_device(host: &str, nothing_to_clean: bool) -> Self {
        Self {
            caches: Group::default(),
            docker: DockerGroup {
                availability: Availability::Remote { host: clip(host) },
                group: Group::new(Vec::new(), None, false),
            },
            home: Group::default(),
            nothing_to_clean,
            system: Group::default(),
            system_notes: Vec::new(),
            worktrees: Group::default(),
        }
    }

    /// `open` holds the directories panes are in, as the drawer's lines use.
    pub(crate) fn new(report: &Report, open: &[PathBuf]) -> Self {
        Self {
            caches: caches(report, open),
            docker: docker(report),
            home: home(&report.home),
            nothing_to_clean: report.items().is_empty(),
            system: system(&report.system),
            system_notes: system_notes(&report.system),
            worktrees: worktrees(report, open),
        }
    }
}

/// The system group, counting what its caps left out and what could not
/// be read.
fn system(found: &super::system::System) -> Group<EntryLine> {
    let mut group = entries(found.found.iter().map(super::system::Entry::line));
    let more = found.more();
    let incomplete = !found.failed.is_empty();
    if more > 0 || incomplete {
        group.count = group.count.saturating_add(more);
        group.truncated |= more > 0;
        group.incomplete = incomplete;
        if let Some(total) = group.total.as_mut() {
            total.at_least = true;
        }
    }
    group
}

/// Why one system group offers nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum SystemNote {
    /// Its preview failed; the error and its causes, as display text.
    Failed { detail: String, part: Part },
    /// A program it needs is not at this absolute path.
    MissingProgram { part: Part, program: String },
    /// Only Linux has it.
    NotLinux { part: Part },
}

fn system_notes(found: &super::system::System) -> Vec<SystemNote> {
    let absent = found.unavailable.iter().map(|(part, absent)| match absent {
        Absent::NotLinux => SystemNote::NotLinux { part: *part },
        Absent::Program(program) => SystemNote::MissingProgram {
            part: *part,
            program: (*program).to_owned(),
        },
    });
    let failed = found.failed.iter().map(|(part, error)| {
        let mut detail = error.to_string();
        let mut source = std::error::Error::source(error);
        while let Some(cause) = source {
            detail.push_str(": ");
            detail.push_str(&cause.to_string());
            source = cause.source();
        }
        SystemNote::Failed {
            detail: clip(&detail),
            part: *part,
        }
    });
    absent.chain(failed).collect()
}

/// The home groups, counting what could not be read.
fn home(found: &super::home::Home) -> Group<EntryLine> {
    let mut group = entries(found.found.iter().map(super::home::Entry::line));
    if !found.failed.is_empty() || !found.incomplete.is_empty() {
        group.incomplete = true;
        if let Some(total) = group.total.as_mut() {
            total.at_least = true;
        }
    }
    group
}

/// A home or system group from its lines; a group with none counts
/// nothing, so it shows no total.
fn entries(lines: impl IntoIterator<Item = EntryLine>) -> Group<EntryLine> {
    let mut lines: Vec<EntryLine> = lines
        .into_iter()
        .map(|line| EntryLine {
            name: clip(&line.name),
            ..line
        })
        .collect();
    // Largest first, so the cap hides the smallest; a system part of one
    // entry goes before the per-package and per-snap lists, which home
    // never has. Stable, so equal lines keep the scan's order.
    lines.sort_by_key(|line| {
        (
            matches!(line.kind, ItemKind::AptPackage | ItemKind::SnapRevision),
            std::cmp::Reverse(line.size.map(|size| size.bytes)),
        )
    });
    if lines.is_empty() {
        return Group::new(lines, None, false);
    }
    let mut total = Total::default();
    for line in &lines {
        let size = line.size;
        total.bytes = total
            .bytes
            .saturating_add(size.map_or(0, |size| size.bytes));
        let bound = line.kind.size_bound(size);
        total.at_least |= bound == Some(Bound::AtLeast) || size.is_none();
        total.up_to |= bound == Some(Bound::UpTo);
    }
    Group::capped(lines, Some(total), false, MAX_ENTRY_LINES)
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
            open: worktree_open(tree, open),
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
    let mut lines: Vec<CacheLine> = found
        .found
        .iter()
        .map(|cache| {
            total.add(Some(cache.size));
            CacheLine {
                kind: cache.kind,
                open: cache_open(cache, open),
                outside_repo: cache.outside_repo,
                path: clip(&cache.path.to_string_lossy()),
                size: cache.size.into(),
            }
        })
        .collect();
    // Largest first, so the cap hides the smallest.
    lines.sort_by_key(|line| std::cmp::Reverse(line.size.bytes));
    let incomplete = !found.incomplete.is_empty() || !found.failed.is_empty();
    total.at_least |= incomplete;
    Group::new(lines, Some(total), incomplete)
}

fn docker_lines(found: &DockerItems) -> (Vec<DockerLine>, Total) {
    let mut total = Total::default();
    let exact = |bytes: u64| Size { bytes, exact: true };
    // Running units first, so the line cap never hides one.
    let mut lines: Vec<DockerLine> = found
        .offered
        .iter()
        .map(|unit| DockerLine::Running {
            containers: unit.unit.containers.len(),
            name: clip(unit.name()),
            project: unit.unit.project.as_deref().map(clip),
            uptime_seconds: unit.uptime.map(|up| up.as_secs()),
            why: unit.why.iter().map(RunningWhy::from).collect(),
        })
        .collect();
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
    // keep-sorted start
    AppCache,
    AptCache,
    AptPackage,
    BuildCache,
    Cache,
    Container,
    Coredump,
    CrashReport,
    DevCache,
    IdeCache,
    Image,
    Journal,
    Prune,
    RotatedLogs,
    RunningContainer,
    SnapdCache,
    SnapRevision,
    SnapUserData,
    TempEntry,
    Trash,
    UserLog,
    Volume,
    Workspace,
    // keep-sorted end
}

/// Which way a size that is not exact may be off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    /// More may be there: the size could not be read in full.
    AtLeast,
    /// Less may be freed: another hard link may keep a file, or only part
    /// of what was measured goes.
    UpTo,
}

/// How a size that may be off is written beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// "≥": more may be there.
    AtLeast,
    /// "≈": it may be off either way.
    Estimate,
    /// "up to": less may be freed.
    UpTo,
}

/// The mark of a size that may be a lower bound, an upper bound, or both;
/// `None` when exact. The drawer and the command line each only word it.
pub(crate) fn bound(at_least: bool, up_to: bool) -> Option<Mark> {
    match (at_least, up_to) {
        (true, true) => Some(Mark::Estimate),
        (false, true) => Some(Mark::UpTo),
        (true, false) => Some(Mark::AtLeast),
        (false, false) => None,
    }
}

impl ItemKind {
    pub(crate) fn of(target: &Target) -> Self {
        match target {
            Target::BuildCache { .. } => Self::BuildCache,
            Target::Cache(_) => Self::Cache,
            Target::Container { .. } => Self::Container,
            Target::Home(entry) => entry.kind,
            Target::Image { .. } => Self::Image,
            Target::Prune(_) => Self::Prune,
            Target::Remote(item) => match item {
                super::RemoteItem::BuildCache { .. } => Self::BuildCache,
                super::RemoteItem::DevCache { .. } => Self::DevCache,
                super::RemoteItem::Image { .. } => Self::Image,
            },
            Target::Running { .. } => Self::RunningContainer,
            Target::System(entry) => entry.kind(),
            Target::Volume { .. } => Self::Volume,
            Target::Workspace(_) => Self::Workspace,
        }
    }

    /// How far an entry of this kind sized `size` may be from what its
    /// removal frees; `None` when exact or unknown. A home entry is counted
    /// once per hard link, so its exact size is an upper bound. The
    /// journal's estimate is one too, since vacuuming keeps the active
    /// files; what a vacuum measured is exact.
    pub(crate) fn size_bound(self, size: Option<Size>) -> Option<Bound> {
        let size = size?;
        match self {
            Self::Journal => (!size.exact).then_some(Bound::UpTo),
            Self::AppCache
            | Self::DevCache
            | Self::IdeCache
            | Self::SnapUserData
            | Self::TempEntry
            | Self::Trash
            | Self::UserLog => Some(if size.exact {
                Bound::UpTo
            } else {
                Bound::AtLeast
            }),
            Self::AptCache
            | Self::AptPackage
            | Self::BuildCache
            | Self::Cache
            | Self::Container
            | Self::Coredump
            | Self::CrashReport
            | Self::Image
            | Self::Prune
            | Self::RotatedLogs
            | Self::RunningContainer
            | Self::SnapdCache
            | Self::SnapRevision
            | Self::Volume
            | Self::Workspace => (!size.exact).then_some(Bound::AtLeast),
        }
    }
}

/// One removable item, named by its kind and the name its group shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ItemRef {
    pub kind: ItemKind,
    pub name: String,
}

impl From<&Target> for ItemRef {
    fn from(target: &Target) -> Self {
        let name = match target {
            Target::BuildCache { .. } => String::new(),
            Target::Cache(cache) => cache.path.to_string_lossy().into_owned(),
            Target::Container { container, .. } => container.name.clone(),
            Target::Home(entry) => entry.name.clone(),
            Target::Image { image, .. } => image.id.clone(),
            Target::Prune(prune) => prune.repo.clone(),
            Target::Remote(item) => match item {
                super::RemoteItem::BuildCache { .. } => String::new(),
                super::RemoteItem::DevCache { row, .. } => (*row).to_owned(),
                super::RemoteItem::Image { id, .. } => id.clone(),
            },
            Target::Running { unit, .. } => unit.name().to_owned(),
            Target::System(entry) => entry.name(),
            Target::Volume { volume, .. } => volume.name.clone(),
            Target::Workspace(tree) => tree.label.clone(),
        };
        Self {
            kind: ItemKind::of(target),
            name: clip(&name),
        }
    }
}
