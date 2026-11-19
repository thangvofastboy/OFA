//! The scan's report as the groups and lines the drawer draws. Pure, so what
//! each group says is tested without a window, and render only walks it.
use crate::{
    cleanup::{
        CacheSize, Docker, DockerItems, Kept, Phase, Report, Step, Unavailable, WorktreeState,
    },
    i18n::{tr, trf},
    merged_cleanup::Skip,
    progress::Progress,
};
use std::{path::Path, time::Duration};

/// The groups, in the order they are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Worktrees,
    Caches,
    Docker,
}

impl Kind {
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Worktrees => "cleanup-group-worktrees",
            Self::Caches => "cleanup-group-caches",
            Self::Docker => "cleanup-group-docker",
        }
    }

    pub(super) fn header_id(self) -> &'static str {
        match self {
            Self::Worktrees => "cleanup-group-worktrees-header",
            Self::Caches => "cleanup-group-caches-header",
            Self::Docker => "cleanup-group-docker-header",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Worktrees => tr("Worktrees"),
            Self::Caches => tr("Build caches"),
            Self::Docker => tr("Docker"),
        }
    }
}

/// What a group could free. `at_least` when a size it counts is only a lower
/// bound or unknown, or the group could not be read in full.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Total {
    pub(super) at_least: bool,
    pub(super) bytes: u64,
}

impl Total {
    pub(super) fn add(&mut self, size: Option<CacheSize>) {
        let Some(size) = size else {
            self.at_least = true;
            return;
        };
        self.bytes += size.bytes();
        self.at_least |= matches!(size, CacheSize::AtLeast(_));
    }

    fn add_bytes(&mut self, bytes: Option<u64>) {
        self.add(bytes.map(CacheSize::Exact));
    }

    pub(super) fn text(self) -> String {
        let size = bytes_text(self.bytes);
        if self.at_least {
            format!("\u{2265} {size}")
        } else {
            size
        }
    }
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub(super) kind: Kind,
    pub(super) lines: Vec<Line>,
    /// Explanations of what is missing or could not be read.
    pub(super) notes: Vec<String>,
    /// `None` when nothing in the group is counted, such as Docker elsewhere.
    pub(super) total: Option<Total>,
}

impl Group {
    pub(super) fn title(&self) -> &'static str {
        self.kind.title()
    }
}

/// `1.5 GiB`, in binary units as the rest of the app shows sizes.
pub(super) fn bytes_text(bytes: u64) -> String {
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

fn size_text(size: Option<CacheSize>) -> Option<String> {
    match size? {
        CacheSize::Exact(bytes) => Some(bytes_text(bytes)),
        CacheSize::AtLeast(bytes) => Some(format!("\u{2265} {}", bytes_text(bytes))),
    }
}

/// Whether a pane is in `path` or below it. Components, not a string prefix,
/// so `/a/app` does not contain `/a/app-2`.
fn inside(open: &[std::path::PathBuf], path: &Path) -> bool {
    open.iter().any(|cwd| cwd.starts_with(path))
}

fn kept_reason(kept: Kept) -> &'static str {
    match kept {
        Kept::CheckFailed => tr("Could not be checked"),
        Kept::Skip(Skip::Dirty) => tr("Has uncommitted or untracked files"),
        Kept::Skip(Skip::IgnoredFiles) => tr("Has ignored files that only this checkout has"),
        Kept::Skip(Skip::HeadMoved) => tr("Has commits after the merge"),
        Kept::Skip(Skip::AgentBusy) => tr("An agent is working in it"),
        Kept::Skip(Skip::ArchiveScript) => tr("Runs an archive script when removed"),
    }
}

fn worktrees(report: &Report, open: &[std::path::PathBuf]) -> Group {
    let found = &report.worktrees;
    let mut total = Total::default();
    let mut lines = Vec::new();
    for tree in &found.workspaces {
        let label = match tree.number {
            Some(number) => format!("{} #{number}", tree.label),
            None => tree.label.clone(),
        };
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
            open: tree.focused || tree.path.as_deref().is_some_and(|p| inside(open, p)),
            reason: Some(reason.to_owned()),
            size: size_text(tree.size),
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
        });
    }
    for prune in &found.prune {
        lines.push(Line {
            label: prune.repo.clone(),
            reason: Some(trf(
                "{} stale Git entries for folders that are gone",
                &[&prune.entries.len()],
            )),
            ..Line::default()
        });
    }
    let notes: Vec<String> = found
        .failed
        .iter()
        .map(|(repo, error)| trf("Could not read worktrees of {}: {}", &[repo, error]))
        .collect();
    total.at_least |= !notes.is_empty();
    Group {
        kind: Kind::Worktrees,
        lines,
        notes,
        total: Some(total),
    }
}

fn caches(report: &Report, open: &[std::path::PathBuf]) -> Group {
    let found = &report.caches;
    let mut total = Total::default();
    let mut lines = Vec::new();
    for cache in &found.found {
        total.add(Some(cache.size));
        lines.push(Line {
            label: cache.path.display().to_string(),
            open: inside(open, &cache.root),
            reason: None,
            size: size_text(Some(cache.size)),
        });
    }
    let mut notes: Vec<String> = found
        .incomplete
        .iter()
        .map(|root| trf("Not scanned in full: {}", &[&root.display()]))
        .collect();
    notes.extend(
        found
            .failed
            .iter()
            .map(|(root, error)| trf("Could not scan {}: {}", &[&root.display(), error])),
    );
    total.at_least |= !notes.is_empty();
    Group {
        kind: Kind::Caches,
        lines,
        notes,
        total: Some(total),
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

fn docker_items(items: &DockerItems) -> (Vec<Line>, Total) {
    let mut total = Total::default();
    let mut lines = Vec::new();
    for image in &items.images {
        total.add_bytes(image.size);
        lines.push(Line {
            label: trf(
                "Image {}",
                &[&image.id.chars().take(12).collect::<String>()],
            ),
            reason: Some(tr("Untagged; nothing uses it").to_owned()),
            size: image.size.map(bytes_text),
            ..Line::default()
        });
    }
    for container in &items.containers {
        let label = match &container.project {
            Some(project) => format!("{} ({project})", container.name),
            None => container.name.clone(),
        };
        let reason = match container.age {
            Some(age) => trf("Stopped {} ago; kept, it may hold data", &[&age_text(age)]),
            None => tr("Stopped; kept, it may hold data").to_owned(),
        };
        lines.push(Line {
            label,
            reason: Some(reason),
            ..Line::default()
        });
    }
    for volume in &items.volumes {
        total.add_bytes(volume.size);
        lines.push(Line {
            label: trf("Volume {}", &[&volume.name]),
            reason: Some(tr("Unused; kept, it may hold database data").to_owned()),
            size: volume.size.map(bytes_text),
            ..Line::default()
        });
    }
    if let Some(bytes) = items.build_cache {
        total.add_bytes(Some(bytes));
        lines.push(Line {
            label: tr("Build cache").to_owned(),
            reason: Some(tr("Rebuilt when needed").to_owned()),
            size: Some(bytes_text(bytes)),
            ..Line::default()
        });
    }
    (lines, total)
}

fn docker(report: &Report) -> Group {
    let (lines, notes, total) = match &report.docker {
        Docker::Local { host, items } => {
            let (lines, mut total) = docker_items(items);
            let mut notes: Vec<String> = items.failed.iter().map(ToString::to_string).collect();
            total.at_least |= !notes.is_empty();
            notes.push(trf("Docker on this machine: {}", &[host]));
            (lines, notes, Some(total))
        }
        Docker::Remote { host } => (
            Vec::new(),
            vec![trf(
                "Docker runs on another machine ({}); it is not cleaned from here.",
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
        notes,
        total,
    }
}

/// Every group of `report`. `open` holds the directories panes are in.
pub(super) fn groups(report: &Report, open: &[std::path::PathBuf]) -> Vec<Group> {
    vec![
        worktrees(report, open),
        caches(report, open),
        docker(report),
    ]
}

/// The scan's line and bar: the phase and its item count, with the bar
/// filling across the three phases. Before the first step there is no
/// fraction to show.
pub(super) fn scanning(step: Option<Step>) -> (String, Progress) {
    let Some(Step { done, phase, total }) = step else {
        return (tr("Scanning...").to_owned(), Progress::Busy);
    };
    let (current, last) = ((done + 1).min(total.max(1)), total.max(1));
    let shown: [&dyn std::fmt::Display; 2] = [&current, &last];
    let (label, index) = match phase {
        Phase::Worktrees => (trf("Scanning\u{2026} worktrees ({}/{})", &shown), 0.),
        Phase::Caches => (trf("Scanning\u{2026} build caches ({}/{})", &shown), 1.),
        Phase::Docker => (trf("Scanning\u{2026} Docker ({}/{})", &shown), 2.),
    };
    let within = if total == 0 {
        0.
    } else {
        (done as f32 / total as f32).min(1.)
    };
    (label, Progress::Working((index + within) / 3.))
}
