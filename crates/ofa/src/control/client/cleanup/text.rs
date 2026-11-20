//! The drawer's state as lines for a person.
use crate::{
    cleanup::{
        Availability, CacheLine, DockerLine, FailureKind, Group, ItemKind, ItemRef, KeptBecause,
        Overview, Phase, RemovalStage, Removed, Size, State, Total, Verdict, WorktreeLine,
    },
    control::client::hosts::bytes,
};
use std::fmt::Write as _;

fn size(size: Size) -> String {
    let text = bytes(size.bytes);
    if size.exact {
        text
    } else {
        format!("\u{2265} {text}")
    }
}

fn total(total: Option<Total>) -> String {
    match total {
        Some(Total { at_least, bytes: n }) if at_least => format!("\u{2265} {}", bytes(n)),
        Some(Total { bytes: n, .. }) => bytes(n),
        None => "-".into(),
    }
}

fn kept(because: KeptBecause) -> &'static str {
    match because {
        KeptBecause::AgentBusy => "an agent is working in it",
        KeptBecause::ArchiveScript => "runs an archive script when removed",
        KeptBecause::CheckFailed => "could not be checked",
        KeptBecause::Dirty => "has uncommitted or untracked files",
        KeptBecause::HeadMoved => "has commits after the merge",
        KeptBecause::IgnoredFiles => "has ignored files only this checkout has",
    }
}

fn item(item: &ItemRef) -> String {
    let kind = match item.kind {
        ItemKind::BuildCache => return "Docker build cache".into(),
        ItemKind::Cache => "cache",
        ItemKind::Container => "container",
        ItemKind::Image => "image",
        ItemKind::Prune => "stale worktree entries of",
        ItemKind::Volume => "volume",
        ItemKind::Workspace => "worktree",
    };
    format!("{kind} {}", item.name)
}

fn worktree(line: &WorktreeLine) -> String {
    match line {
        WorktreeLine::Workspace {
            kept: because,
            name,
            number,
            open,
            path,
            size: found,
            verdict,
            ..
        } => {
            let state = match (verdict, because) {
                (Verdict::Removable, _) => "removable".to_owned(),
                (Verdict::NoPrData, _) => "pull request not looked up".to_owned(),
                (Verdict::Kept, Some(because)) => format!("kept, {}", kept(*because)),
                (Verdict::Kept, None) => "kept".to_owned(),
            };
            let number = number.map(|n| format!(" #{n}")).unwrap_or_default();
            let found = found.map(|s| format!(", {}", size(s))).unwrap_or_default();
            let open = if *open { ", you are in it" } else { "" };
            let path = path.as_deref().map(|p| format!(" {p}")).unwrap_or_default();
            format!("{name}{number} ({state}{found}{open}){path}")
        }
        WorktreeLine::Unmanaged {
            locked,
            path,
            prunable,
            size: found,
            ..
        } => {
            let note = match (locked, prunable) {
                (true, _) => "locked, listed only",
                (_, true) => "its folder is gone, listed only",
                _ => "no workspace, listed only",
            };
            let found = found.map(|s| format!(", {}", size(s))).unwrap_or_default();
            format!("{path} ({note}{found})")
        }
        WorktreeLine::Prune { entries, repo } => {
            format!("{repo} ({entries} stale Git entries for folders that are gone)")
        }
    }
}

fn cache(line: &CacheLine) -> String {
    let open = if line.open { ", you are in it" } else { "" };
    format!("{} ({}{open})", line.path, size(line.size))
}

fn docker_line(line: &DockerLine) -> String {
    let sized = |s: &Option<Size>| s.map(|s| format!(" ({})", size(s))).unwrap_or_default();
    match line {
        DockerLine::BuildCache { size: found } => format!("build cache ({})", size(*found)),
        DockerLine::Container { name, .. } => format!("container {name} (stopped; may hold data)"),
        DockerLine::Image { id, size } => format!("image {id}{}", sized(size)),
        DockerLine::Volume { name, size } => {
            format!(
                "volume {name}{} (unused; may hold database data)",
                sized(size)
            )
        }
    }
}

/// A group's header and its lines, with how many were left out.
fn group<T>(title: &str, group: &Group<T>, line: impl Fn(&T) -> String, out: &mut String) {
    let _ = write!(
        out,
        "{title}: {} found, {}",
        group.count,
        total(group.total)
    );
    if group.incomplete {
        out.push_str(" (not all of it could be read)");
    }
    for each in &group.lines {
        let _ = write!(out, "\n  {}", line(each));
    }
    if group.truncated {
        let _ = write!(
            out,
            "\n  ... and {} more; `--json` has the totals",
            group.count - group.lines.len()
        );
    }
}

fn report(report: &Overview, removed: Option<&Removed>) -> String {
    let mut out = String::new();
    if report.nothing_to_clean {
        out.push_str("Nothing to clean up.\n");
    }
    group("Worktrees", &report.worktrees, worktree, &mut out);
    out.push('\n');
    group("Build caches", &report.caches, cache, &mut out);
    out.push('\n');
    let docker = &report.docker;
    let title = match &docker.availability {
        Availability::Local { host } => format!("Docker on this machine ({host})"),
        Availability::Remote { host } => {
            format!("Docker runs on another machine ({host}); not cleaned from here")
        }
        Availability::NotInstalled => "Docker is not installed".into(),
        Availability::NotResponding { .. } => "Docker is not running".into(),
    };
    group(&title, &docker.group, docker_line, &mut out);
    if let Some(removed) = removed {
        let _ = write!(
            out,
            "\nLast removal freed {}; {} left alone, {} still waiting for Herdr",
            size(removed.freed),
            removed.skipped,
            removed.pending
        );
    }
    out
}

pub(super) fn state(state: &State) -> String {
    match state {
        State::Closed => "No Clean up drawer is open; `ofa cleanup open` opens it".into(),
        State::Scanning { step: None } => "Scanning".into(),
        State::Scanning { step: Some(step) } => {
            let phase = match step.phase {
                Phase::Caches => "build caches",
                Phase::Docker => "Docker",
                Phase::Worktrees => "worktrees",
            };
            format!("Scanning {phase} ({}/{})", step.done + 1, step.total.max(1))
        }
        State::Removing {
            current,
            done,
            stage,
            total,
        } => {
            let part = match stage {
                RemovalStage::Items => "Removing",
                RemovalStage::Worktrees => "Asking Herdr to remove worktrees:",
            };
            let current = current
                .as_ref()
                .map(|current| format!(", now {}", item(current)))
                .unwrap_or_default();
            format!("{part} {done} of {total} done{current}")
        }
        State::Failed { message, reason } => {
            let why = match reason {
                FailureKind::Busy => "another scan is still running or stopping",
                FailureKind::NotLocal => "the window does not show this machine's own session",
                FailureKind::RemovalBusy => "a scan or removal is still running or stopping",
                FailureKind::RemovalStopped => "the removal stopped unexpectedly",
                FailureKind::ScanFailed => "the scan failed",
                FailureKind::SpawnFailed => "the scan could not start",
                FailureKind::Stopped => "the scan stopped unexpectedly",
            };
            match message {
                Some(message) => format!("Clean up has nothing to show: {why}: {message}"),
                None => format!("Clean up has nothing to show: {why}"),
            }
        }
        State::Report {
            last_removal,
            report: found,
        } => report(found, last_removal.as_ref()),
    }
}
