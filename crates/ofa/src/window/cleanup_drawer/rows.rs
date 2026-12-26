//! The scan's report as the groups and lines the drawer draws. Pure, so what
//! each group says is tested without a window, and render only walks it.
use crate::{
    cleanup::{
        CacheSize, Docker, DockerItems, FreedGroup, Item, Kept, Mark, Phase, RemoteItem, Report,
        RunningUnit, Step, SystemNote, Target, Unavailable, Why, WorktreeState, bound, cache_open,
        clip, inside, running_open, worktree_open,
    },
    i18n::{tr, trf},
    merged_cleanup::Skip,
    progress::Progress,
};
use std::{iter::Peekable, path::Path, time::Duration};

/// The groups, in the order they are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Worktrees,
    Caches,
    Docker,
    DevCaches,
    AppCaches,
    TempFiles,
    Logs,
    Ide,
    System,
}

impl Kind {
    /// In the order the groups are drawn.
    pub(super) const ALL: &'static [Self] = &[
        Self::Worktrees,
        Self::Caches,
        Self::Docker,
        Self::DevCaches,
        Self::AppCaches,
        Self::TempFiles,
        Self::Logs,
        Self::Ide,
        Self::System,
    ];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Worktrees => "cleanup-group-worktrees",
            Self::Caches => "cleanup-group-caches",
            Self::Docker => "cleanup-group-docker",
            Self::DevCaches => "cleanup-group-dev-caches",
            Self::AppCaches => "cleanup-group-app-caches",
            Self::TempFiles => "cleanup-group-temp-files",
            Self::Logs => "cleanup-group-logs",
            Self::Ide => "cleanup-group-ide",
            Self::System => "cleanup-group-system",
        }
    }

    pub(super) fn header_id(self) -> &'static str {
        match self {
            Self::Worktrees => "cleanup-group-worktrees-header",
            Self::Caches => "cleanup-group-caches-header",
            Self::Docker => "cleanup-group-docker-header",
            Self::DevCaches => "cleanup-group-dev-caches-header",
            Self::AppCaches => "cleanup-group-app-caches-header",
            Self::TempFiles => "cleanup-group-temp-files-header",
            Self::Logs => "cleanup-group-logs-header",
            Self::Ide => "cleanup-group-ide-header",
            Self::System => "cleanup-group-system-header",
        }
    }

    /// The drawer group that shows `group`'s rows.
    pub(super) fn of(group: FreedGroup) -> Self {
        match group {
            FreedGroup::Worktrees => Self::Worktrees,
            FreedGroup::Caches => Self::Caches,
            FreedGroup::Docker => Self::Docker,
            FreedGroup::DevCaches => Self::DevCaches,
            FreedGroup::AppCaches => Self::AppCaches,
            FreedGroup::TempFiles => Self::TempFiles,
            FreedGroup::Logs => Self::Logs,
            FreedGroup::IdeCaches => Self::Ide,
            FreedGroup::System(_) => Self::System,
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Worktrees => tr("Worktrees"),
            Self::Caches => tr("Build caches"),
            Self::Docker => tr("Docker"),
            Self::DevCaches => tr("Dev tool caches"),
            Self::AppCaches => tr("App caches"),
            Self::TempFiles => tr("Trash and old temp files"),
            Self::Logs => tr("Logs"),
            Self::Ide => tr("IDE and agent caches"),
            Self::System => tr("System (administrator)"),
        }
    }
}

/// What a group could free. `at_least` when a size it counts is only a lower
/// bound or unknown, or the group could not be read in full.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Total {
    pub(super) at_least: bool,
    pub(super) bytes: u64,
    /// The bytes are an upper bound, as another hard link may keep some.
    pub(super) up_to: bool,
}

impl Total {
    pub(super) fn add(&mut self, size: Option<CacheSize>) {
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

    pub(super) fn text(self) -> String {
        bounded(self.bytes, self.at_least, self.up_to)
    }
}

/// `bytes` with the way it may be off: "≈" when it may be off either way,
/// "up to" for an upper bound, "≥" for a lower one.
pub(super) fn bounded(bytes: u64, at_least: bool, up_to: bool) -> String {
    let size = bytes_text(bytes);
    match bound(at_least, up_to) {
        Some(Mark::Estimate) => format!("\u{2248} {size}"),
        Some(Mark::UpTo) => self::up_to(&size),
        Some(Mark::AtLeast) => format!("\u{2265} {size}"),
        None => size,
    }
}

/// `size` as a bound a removal may not reach.
pub(super) fn up_to(size: &str) -> String {
    trf("up to {}", &[&size])
}

/// One entry of a group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Line {
    pub(super) label: String,
    /// A pane or the focused workspace is inside it.
    pub(super) open: bool,
    /// Why it is kept, or what it is.
    pub(super) reason: Option<String>,
    pub(super) size: Option<String>,
    /// Which of the report's removable items this is, as an index into
    /// `Report::items`; `None` for what is only listed.
    pub(super) item: Option<usize>,
    /// Removing it asks for the administrator's password.
    pub(super) lock: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub(super) kind: Kind,
    pub(super) lines: Vec<Line>,
    /// Entries past the scan's caps, which no line is drawn for.
    pub(super) more: usize,
    /// Explanations of what is missing or could not be read.
    pub(super) notes: Vec<String>,
    /// `None` when nothing in the group is counted, such as Docker elsewhere.
    pub(super) total: Option<Total>,
}

/// The most lines a group draws while a removal runs. The removal's
/// spinner redraws the drawer every frame, and no line can be ticked then.
pub(super) const LOCKED_LINES: usize = 50;

impl Group {
    pub(super) fn title(&self) -> &'static str {
        self.kind.title()
    }

    /// The lines to draw and how many are left out: every line, or only the
    /// first [`LOCKED_LINES`] while a removal runs.
    pub(super) fn shown(&self, locked: bool) -> (&[Line], usize) {
        let cap = if locked { LOCKED_LINES } else { usize::MAX };
        let (shown, rest) = self.lines.split_at(self.lines.len().min(cap));
        (shown, rest.len())
    }
}

/// `1.5 GiB`, in binary units as the rest of the app shows sizes.
pub(crate) fn bytes_text(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KiB", "MiB", "GiB", "TiB", "PiB"] {
        if value < 1024. {
            break;
        }
        value /= 1024.;
        unit = next;
    }
    if unit == "B" {
        return format!("{bytes} B");
    }
    format!("{value:.1} {unit}")
}

pub(super) fn size_text(size: Option<CacheSize>) -> Option<String> {
    match size? {
        CacheSize::Exact(bytes) => Some(bytes_text(bytes)),
        CacheSize::AtLeast(bytes) => Some(format!("\u{2265} {}", bytes_text(bytes))),
    }
}

pub(super) fn kept_reason(kept: Kept) -> &'static str {
    match kept {
        Kept::CheckFailed => tr("Could not be checked"),
        Kept::Skip(Skip::Dirty) => tr("Has uncommitted or untracked files"),
        Kept::Skip(Skip::IgnoredFiles) => tr("Has ignored files that only this checkout has"),
        Kept::Skip(Skip::HeadMoved) => tr("Has commits after the merge"),
        Kept::Skip(Skip::AgentBusy) => tr("An agent is working in it"),
        Kept::Skip(Skip::ArchiveScript) => tr("Runs an archive script when removed"),
    }
}

/// The indices of the `items` of one kind, in order, for [`claim`].
pub(super) fn of_kind<'a>(
    items: &'a [Item],
    is_kind: impl Fn(&Target) -> bool + 'a,
) -> Peekable<impl Iterator<Item = usize> + 'a> {
    items
        .iter()
        .enumerate()
        .filter(move |(_, item)| is_kind(item.target()))
        .map(|(index, _)| index)
        .peekable()
}

/// The next of `indices` when its item is the one `is` accepts. A kind's
/// items are in the order its lines are, so each line takes the next one:
/// equal twins get one index each, and finding one costs no search.
pub(super) fn claim(
    indices: &mut Peekable<impl Iterator<Item = usize>>,
    items: &[Item],
    is: impl Fn(&Target) -> bool,
) -> Option<usize> {
    indices.next_if(|index| items.get(*index).is_some_and(|item| is(item.target())))
}

fn workspace_label(label: &str, number: Option<u64>) -> String {
    match number {
        Some(number) => format!("{label} #{number}"),
        None => label.to_owned(),
    }
}

fn image_label(id: &str) -> String {
    trf("Image {}", &[&id.chars().take(12).collect::<String>()])
}

fn container_label(name: &str, project: Option<&str>) -> String {
    match project {
        Some(project) => format!("{name} ({project})"),
        None => name.to_owned(),
    }
}

fn volume_label(name: &str) -> String {
    trf("Volume {}", &[&name])
}

/// A compose project with its container count, or the lone container.
fn running_label(unit: &RunningUnit) -> String {
    let count = unit.unit.containers.len();
    match &unit.unit.project {
        Some(project) if count > 1 => {
            format!("{project} ({})", trf("{} containers", &[&count]))
        }
        _ => unit.name().to_owned(),
    }
}

/// "Running; " and each reason, in the scan's order.
fn running_reason(unit: &RunningUnit) -> String {
    let hours = Duration::from_secs(unit.policy.idle_hours.saturating_mul(3600));
    let days = Duration::from_secs(unit.policy.max_uptime_days.saturating_mul(86_400));
    let reasons: Vec<String> = unit
        .why
        .iter()
        .map(|why| match why {
            Why::Orphaned {
                in_work_tree: false,
            } => tr("Its project folder is gone").to_owned(),
            Why::Orphaned { in_work_tree: true } => {
                tr("Its project folder is gone from a Git checkout").to_owned()
            }
            Why::TaskEnded => tr("Its task has ended").to_owned(),
            Why::Idle => trf("Idle for {}", &[&age_text(hours)]),
            Why::LongRunning => trf("Running for {}", &[&age_text(unit.uptime.unwrap_or(days))]),
        })
        .collect();
    format!("{}; {}", tr("Running"), reasons.join("; "))
}

/// What a removable item is called, in the lines and in the result.
pub(super) fn label(target: &Target) -> String {
    match target {
        Target::BuildCache { .. } => tr("Build cache").to_owned(),
        Target::Cache(cache) => cache.path.display().to_string(),
        Target::Container { container, .. } => {
            container_label(&container.name, container.project.as_deref())
        }
        Target::Home(entry) => super::home_rows::home_label(entry),
        Target::Image { image, .. } => image_label(&image.id),
        Target::Prune(prune) => prune.repo.clone(),
        Target::Remote(item) => match item {
            RemoteItem::BuildCache { .. } => tr("Build cache").to_owned(),
            RemoteItem::DevCache { path, .. } => path.clone(),
            RemoteItem::Image { id, .. } => image_label(id),
        },
        Target::Running { unit, .. } => running_label(unit),
        Target::System(entry) => super::home_rows::system_label(entry),
        Target::Volume { volume, .. } => volume_label(&volume.name),
        Target::Workspace(tree) => workspace_label(&tree.label, tree.number),
    }
}

fn worktrees(report: &Report, open: &[std::path::PathBuf], items: &[Item]) -> Group {
    let found = &report.worktrees;
    let mut total = Total::default();
    let mut lines = Vec::new();
    let mut workspaces = of_kind(items, |target| matches!(target, Target::Workspace(_)));
    let mut prunes = of_kind(items, |target| matches!(target, Target::Prune(_)));
    for tree in &found.workspaces {
        let label = workspace_label(&tree.label, tree.number);
        let reason = match tree.state {
            WorktreeState::Removable => {
                total.add(tree.size);
                tr("Merged and clean")
            }
            WorktreeState::Kept(kept) => kept_reason(kept),
            WorktreeState::NoPrData => {
                // Whether it merged is unknown, so more may be freeable.
                total.at_least = true;
                tr("Pull request not looked up yet")
            }
        };
        lines.push(Line {
            label,
            open: worktree_open(tree, open),
            reason: Some(reason.to_owned()),
            size: size_text(tree.size),
            item: claim(
                &mut workspaces,
                items,
                |target| matches!(target, Target::Workspace(t) if t == tree),
            ),
            ..Line::default()
        });
    }
    for tree in &found.unmanaged {
        let label = match &tree.branch {
            Some(branch) => format!("{} ({branch})", tree.path),
            None => tree.path.clone(),
        };
        let reason = if tree.locked {
            tr("No workspace; locked, listed only")
        } else if tree.prunable.is_some() {
            tr("No workspace; its folder is gone, listed only")
        } else {
            tr("No workspace; listed only")
        };
        lines.push(Line {
            label,
            open: inside(open, Path::new(&tree.path)),
            reason: Some(reason.to_owned()),
            size: size_text(tree.size),
            ..Line::default()
        });
    }
    for prune in &found.prune {
        lines.push(Line {
            label: prune.repo.clone(),
            reason: Some(trf(
                "{} stale Git entries for folders that are gone",
                &[&prune.entries.len()],
            )),
            item: claim(
                &mut prunes,
                items,
                |target| matches!(target, Target::Prune(p) if p == prune),
            ),
            ..Line::default()
        });
    }
    let notes: Vec<String> = found
        .failed
        .iter()
        .map(|(repo, error)| {
            trf(
                "Could not read worktrees of {}: {}",
                &[repo, &clip(&error.to_string())],
            )
        })
        .collect();
    total.at_least |= !notes.is_empty();
    Group {
        kind: Kind::Worktrees,
        lines,
        more: 0,
        notes,
        total: Some(total),
    }
}

fn caches(report: &Report, open: &[std::path::PathBuf], items: &[Item]) -> Group {
    let found = &report.caches;
    let mut total = Total::default();
    let mut lines = Vec::new();
    let mut caches = of_kind(items, |target| matches!(target, Target::Cache(_)));
    for cache in &found.found {
        total.add(Some(cache.size));
        lines.push(Line {
            label: cache.path.display().to_string(),
            open: cache_open(cache, open),
            reason: cache_reason(cache.busy, cache.kind, cache.outside_repo, cache.walked)
                .map(str::to_owned),
            size: size_text(Some(cache.size)),
            item: claim(
                &mut caches,
                items,
                |target| matches!(target, Target::Cache(c) if c == cache),
            ),
            ..Line::default()
        });
    }
    let mut notes: Vec<String> = found
        .incomplete
        .iter()
        .map(|root| trf("Not scanned in full: {}", &[&root.display()]))
        .collect();
    notes.extend(found.failed.iter().map(|(root, error)| {
        trf(
            "Could not scan {}: {}",
            &[&root.display(), &clip(&error.to_string())],
        )
    }));
    total.at_least |= !notes.is_empty();
    Group {
        kind: Kind::Caches,
        lines,
        more: 0,
        notes,
        total: Some(total),
    }
}

/// Why a project artifact is not simply a build cache to drop, the most
/// pressing first: a program in its project, a kind that may hold what the
/// user made, then where it was found.
fn cache_reason(
    busy: bool,
    kind: crate::cleanup::Kind,
    outside_repo: bool,
    walked: bool,
) -> Option<&'static str> {
    use crate::cleanup::Kind as Cache;
    if busy {
        return Some(tr("A program is working in this project"));
    }
    match kind {
        Cache::Venv => Some(tr(
            "Python environment: may hold packages you installed by hand",
        )),
        Cache::Dist => Some(tr("Build output (ignored by Git)")),
        _ if outside_repo => Some(tr("Not in a Git repository")),
        _ if walked => Some(tr("Not in a Herdr workspace")),
        _ => None,
    }
}

/// `3d`, `5h`, or `12m`, for a container's age.
fn age_text(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    match minutes {
        0..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

fn docker_items(
    found: &DockerItems,
    open: &[std::path::PathBuf],
    items: &[Item],
) -> (Vec<Line>, Total) {
    let mut total = Total::default();
    let mut lines = Vec::new();
    // Running units first, before images, so no cap hides a ticked one.
    let mut running = of_kind(items, |target| matches!(target, Target::Running { .. }));
    for unit in &found.offered {
        lines.push(Line {
            label: running_label(unit),
            open: running_open(unit, open),
            reason: Some(running_reason(unit)),
            item: claim(
                &mut running,
                items,
                |target| matches!(target, Target::Running { unit: u, .. } if u == unit),
            ),
            ..Line::default()
        });
    }
    let mut images = of_kind(items, |target| matches!(target, Target::Image { .. }));
    let mut containers = of_kind(items, |target| matches!(target, Target::Container { .. }));
    let mut volumes = of_kind(items, |target| matches!(target, Target::Volume { .. }));
    let mut build_cache = of_kind(items, |target| matches!(target, Target::BuildCache { .. }));
    for image in &found.images {
        total.add_bytes(image.size);
        lines.push(Line {
            label: image_label(&image.id),
            reason: Some(tr("Untagged; nothing uses it").to_owned()),
            size: image.size.map(bytes_text),
            item: claim(
                &mut images,
                items,
                |target| matches!(target, Target::Image { image: i, .. } if i == image),
            ),
            ..Line::default()
        });
    }
    for container in &found.containers {
        let label = container_label(&container.name, container.project.as_deref());
        let reason = match container.age {
            Some(age) => trf("Stopped {} ago; kept, it may hold data", &[&age_text(age)]),
            None => tr("Stopped; kept, it may hold data").to_owned(),
        };
        lines.push(Line {
            label,
            reason: Some(reason),
            item: claim(
                &mut containers,
                items,
                |target| matches!(target, Target::Container { container: c, .. } if c == container),
            ),
            ..Line::default()
        });
    }
    for volume in &found.volumes {
        total.add_bytes(volume.size);
        lines.push(Line {
            label: volume_label(&volume.name),
            reason: Some(tr("Unused; kept, it may hold database data").to_owned()),
            size: volume.size.map(bytes_text),
            item: claim(
                &mut volumes,
                items,
                |target| matches!(target, Target::Volume { volume: v, .. } if v == volume),
            ),
            ..Line::default()
        });
    }
    if let Some(bytes) = found.build_cache {
        total.add_bytes(Some(bytes));
        lines.push(Line {
            label: tr("Build cache").to_owned(),
            reason: Some(tr("Rebuilt when needed").to_owned()),
            size: Some(bytes_text(bytes)),
            item: claim(&mut build_cache, items, |target| {
                matches!(target, Target::BuildCache { .. })
            }),
            ..Line::default()
        });
    }
    (lines, total)
}

fn docker(report: &Report, open: &[std::path::PathBuf], items: &[Item]) -> Group {
    let (lines, notes, total) = match &report.docker {
        Docker::Local { host, items: found } => {
            let (lines, mut total) = docker_items(found, open, items);
            let mut notes: Vec<String> = found
                .failed
                .iter()
                .map(|error| clip(&error.to_string()))
                .collect();
            total.at_least |= !notes.is_empty();
            notes.push(trf("Docker on this machine: {}", &[host]));
            (lines, notes, Some(total))
        }
        Docker::Remote { host } => (
            Vec::new(),
            vec![trf(
                "Docker at {} is not known to run on this machine; it is not cleaned from here.",
                &[host],
            )],
            None,
        ),
        Docker::Unavailable(Unavailable::NotInstalled) => (
            Vec::new(),
            vec![tr("Docker is not installed.").to_owned()],
            None,
        ),
        Docker::Unavailable(Unavailable::NotResponding(detail)) => {
            let mut notes = vec![tr("Docker is not running.").to_owned()];
            if !detail.is_empty() {
                notes.push(detail.chars().take(200).collect());
            }
            (Vec::new(), notes, None)
        }
    };
    Group {
        kind: Kind::Docker,
        lines,
        more: 0,
        notes,
        total,
    }
}

/// Every group of `report`. `open` holds the directories panes are in, and
/// each line that can be removed names its place in `report.items()`.
#[cfg(test)]
pub(super) fn groups(report: &Report, open: &[std::path::PathBuf]) -> Vec<Group> {
    let notes = crate::cleanup::Overview::new(report, open).system_notes;
    groups_of(report, open, &report.items(), &notes)
}

/// [`groups`] over `items`, which are `report.items()`, read once, and the
/// overview's `system_notes`.
pub(super) fn groups_of(
    report: &Report,
    open: &[std::path::PathBuf],
    items: &[Item],
    system_notes: &[SystemNote],
) -> Vec<Group> {
    let mut groups = vec![
        worktrees(report, open, items),
        caches(report, open, items),
        docker(report, open, items),
    ];
    groups.extend(super::home_rows::home(report, items));
    groups.push(super::home_rows::system(report, items, system_notes));
    groups
}

/// The scan's line and bar: the phase and its item count, with the bar
/// filling across [`Phase::STEPPED`]. Before the first step, or for a phase
/// outside it, there is no fraction to show.
pub(super) fn scanning(step: Option<Step>) -> (String, Progress) {
    let Some(Step { done, phase, total }) = step else {
        return (tr("Scanning...").to_owned(), Progress::Busy);
    };
    let (current, last) = ((done + 1).min(total.max(1)), total.max(1));
    let shown: [&dyn std::fmt::Display; 2] = [&current, &last];
    let label = match phase {
        Phase::Worktrees => trf("Scanning\u{2026} worktrees ({}/{})", &shown),
        Phase::Caches => trf("Scanning\u{2026} build caches ({}/{})", &shown),
        Phase::Docker => trf("Scanning\u{2026} Docker ({}/{})", &shown),
        Phase::Home => trf(
            "Scanning\u{2026} your caches and temp files ({}/{})",
            &shown,
        ),
        Phase::System => trf(
            "Scanning\u{2026} system caches, packages and logs ({}/{})",
            &shown,
        ),
    };
    let Some(index) = Phase::STEPPED.iter().position(|stepped| *stepped == phase) else {
        return (label, Progress::Busy);
    };
    let within = if total == 0 {
        0.
    } else {
        (done as f32 / total as f32).min(1.)
    };
    let fraction = (index as f32 + within) / Phase::STEPPED.len() as f32;
    (label, Progress::Working(fraction))
}
