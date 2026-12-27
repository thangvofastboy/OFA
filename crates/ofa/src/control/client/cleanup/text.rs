//! The drawer's state as lines for a person.
use crate::{
    cleanup::{
        Availability, Bound, CacheLine, DockerLine, EntryLine, Group, ItemKind, ItemRef,
        KeptBecause, Mark, Overview, Phase, RemovalStage, Removed, RunningWhy, Size, StartedBy,
        State, SystemNote, SystemPart, Total, Verdict, WorktreeLine, bound,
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

/// A bound a removal may not reach, such as a hard-linked home entry's.
fn up_to(text: &str) -> String {
    format!("up to {text}")
}

/// `n` bytes with the way it may be off, as the drawer says it: "≈" when
/// either way, "up to" for an upper bound, "≥" for a lower one.
fn bounded(n: u64, at_least: bool, upper: bool) -> String {
    let text = bytes(n);
    match bound(at_least, upper) {
        Some(Mark::Estimate) => format!("\u{2248} {text}"),
        Some(Mark::UpTo) => up_to(&text),
        Some(Mark::AtLeast) => format!("\u{2265} {text}"),
        None => text,
    }
}

fn total(total: Option<Total>) -> String {
    match total {
        Some(Total {
            at_least,
            bytes: n,
            up_to,
        }) => bounded(n, at_least, up_to),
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

/// An item as its kind and name; kinds that are one of a kind may have
/// no name.
fn named(kind: ItemKind, name: &str) -> String {
    let kind = match kind {
        // keep-sorted start
        ItemKind::AppCache => "app cache",
        ItemKind::AptCache => "apt package cache",
        ItemKind::AptPackage => "package",
        ItemKind::BuildCache => return "Docker build cache".into(),
        ItemKind::Cache => "cache",
        ItemKind::Container => "container",
        ItemKind::Coredump => "core dumps",
        ItemKind::CrashReport => "crash reports",
        ItemKind::DevCache => "dev tool cache",
        ItemKind::IdeCache => "IDE cache",
        ItemKind::Image => "image",
        ItemKind::Journal => "system journal",
        ItemKind::Prune => "stale worktree entries of",
        ItemKind::RotatedLogs => "rotated system logs",
        ItemKind::RunningContainer => "running container",
        ItemKind::SnapdCache => "snapd download cache",
        ItemKind::SnapRevision => "old snap revision",
        ItemKind::SnapUserData => "snap data",
        ItemKind::TempEntry => "old temp entry",
        ItemKind::Trash => "Trash",
        ItemKind::UserLog => "log",
        ItemKind::Volume => "volume",
        ItemKind::Workspace => "worktree",
        // keep-sorted end
    };
    if name.is_empty() {
        kind.to_owned()
    } else {
        format!("{kind} {name}")
    }
}

/// `text` with its control characters and bidirectional overrides
/// escaped, so a name cannot split the lines around it or reorder how they
/// read.
pub(super) fn printable(text: &str) -> String {
    text.chars()
        .fold(String::with_capacity(text.len()), |mut out, c| {
            if c.is_control() {
                out.extend(c.escape_debug());
            } else if matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}') {
                out.extend(c.escape_unicode());
            } else {
                out.push(c);
            }
            out
        })
}

fn item(item: &ItemRef) -> String {
    printable(&named(item.kind, &item.name))
}

fn entry(line: &EntryLine) -> String {
    let found = line
        .size
        .map(|s| match line.kind.size_bound(Some(s)) {
            Some(Bound::UpTo) => format!(" ({})", up_to(&bytes(s.bytes))),
            _ => format!(" ({})", size(s)),
        })
        .unwrap_or_default();
    format!("{}{found}", named(line.kind, &line.name))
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
    let outside = if line.outside_repo {
        ", not in a Git repository"
    } else {
        ""
    };
    format!("{} ({}{outside}{open})", line.path, size(line.size))
}

fn docker_line(line: &DockerLine) -> String {
    let sized = |s: &Option<Size>| s.map(|s| format!(" ({})", size(s))).unwrap_or_default();
    match line {
        DockerLine::BuildCache { size: found } => format!("build cache ({})", size(*found)),
        DockerLine::Container { name, .. } => format!("container {name} (stopped; may hold data)"),
        DockerLine::Image { id, size } => format!("image {id}{}", sized(size)),
        DockerLine::Running {
            containers,
            name,
            why,
            ..
        } => {
            let reasons: Vec<&str> = why.iter().copied().map(running_why).collect();
            format!(
                "running {name} ({containers} containers; would be stopped, not removed: {})",
                reasons.join(", ")
            )
        }
        DockerLine::Volume { name, size } => {
            format!(
                "volume {name}{} (unused; may hold database data)",
                sized(size)
            )
        }
    }
}

fn running_why(why: RunningWhy) -> &'static str {
    match why {
        RunningWhy::Orphaned => "its project folder is gone",
        RunningWhy::TaskEnded => "its task has ended",
        RunningWhy::Idle => "idle",
        RunningWhy::LongRunning => "running for long",
    }
}

/// A group's header and its lines, with how many were left out.
fn group<T>(title: &str, group: &Group<T>, line: impl Fn(&T) -> String, out: &mut String) {
    let _ = write!(
        out,
        "{}: {} found, {}",
        printable(title),
        group.count,
        total(group.total)
    );
    if group.incomplete {
        out.push_str(" (not all of it could be read)");
    }
    for each in &group.lines {
        let _ = write!(out, "\n  {}", printable(&line(each)));
    }
    if group.truncated {
        let _ = write!(
            out,
            "\n  ... and {} more; `--json` has the totals",
            group.count - group.lines.len()
        );
    }
}

/// Which system group a note is about, and why it offers nothing.
fn system_note(note: &SystemNote) -> String {
    let (part, why) = match note {
        SystemNote::Failed { detail, part } => {
            (part, format!("could not be read: {}", printable(detail)))
        }
        SystemNote::MissingProgram { part, program } => {
            (part, format!("needs {}", printable(program)))
        }
        SystemNote::NotLinux { part } => (part, "only on Linux".to_owned()),
    };
    let part = match part {
        SystemPart::AptCache => "apt package cache",
        SystemPart::Packages => "unused packages and old kernels",
        SystemPart::Snaps => "old snap revisions",
        SystemPart::Journal => "system journal",
        SystemPart::RotatedLogs => "rotated system logs",
        SystemPart::CrashReports => "crash reports",
        SystemPart::Coredumps => "core dumps",
        SystemPart::SnapdCache => "snapd download cache",
    };
    format!("{part}: {why}")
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
            format!("Docker at {host} is not known to run on this machine; not cleaned from here")
        }
        Availability::NotInstalled => "Docker is not installed".into(),
        Availability::NotResponding { .. } => "Docker is not running".into(),
    };
    group(&title, &docker.group, docker_line, &mut out);
    // An empty home or system group prints nothing at all.
    for (title, found) in [
        ("Your caches and temp files", &report.home),
        ("System caches, packages and logs", &report.system),
    ] {
        if found.count > 0 {
            out.push('\n');
            group(title, found, entry, &mut out);
        }
    }
    if !report.system_notes.is_empty() {
        out.push_str("\nSystem groups not offered here:");
        for note in &report.system_notes {
            let _ = write!(out, "\n  {}", system_note(note));
        }
        out.push('\n');
    }
    if let Some(removed) = removed {
        last_removal(removed, &mut out);
    }
    out
}

/// What the last removal freed and left, and what an SSH device may already
/// have removed.
fn last_removal(removed: &Removed, out: &mut String) {
    // An older app sends no bound: its inexact total is a lower one.
    let freed = match (removed.at_least, removed.up_to) {
        (false, false) => size(removed.freed),
        (at_least, up_to) => bounded(removed.freed.bytes, at_least, up_to),
    };
    let _ = write!(
        out,
        "\nLast removal freed {freed}; {} left alone, {} still waiting for Herdr",
        removed.skipped, removed.pending
    );
    let Some(summary) = removed
        .report
        .as_ref()
        .filter(|summary| !summary.unconfirmed.is_empty())
    else {
        return;
    };
    out.push_str("\nMay already be gone:");
    for stayed in &summary.unconfirmed {
        let _ = write!(
            out,
            "\n  {}: {}",
            printable(&stayed.name),
            printable(&stayed.reason)
        );
    }
    if summary.more_unconfirmed > 0 {
        let _ = write!(out, "\n  and {} more", summary.more_unconfirmed);
    }
    out.push('\n');
}

/// `state` of a scan that ran on the SSH device `host`. Its items are
/// listed in the drawer only, and this machine's groups are not its.
pub(super) fn on_device(found_state: &State, host: &str) -> String {
    let body = match found_state {
        State::Report {
            last_removal: removed,
            report: found,
        } => {
            let mut out = if found.nothing_to_clean {
                "Nothing to clean up.\n".to_owned()
            } else {
                "What it found is listed in the Clean up drawer, where the person at the computer removes it.\n".to_owned()
            };
            if let Some(removed) = removed {
                last_removal(removed, &mut out);
            }
            out
        }
        _ => state(found_state),
    };
    format!("SSH device {}\n{body}", printable(host))
}

pub(super) fn state(state: &State) -> String {
    match state {
        State::Closed => "No Clean up drawer is open; `ofa cleanup open` opens it".into(),
        State::Scanning { step: None } => "Scanning".into(),
        State::Scanning { step: Some(step) } => {
            let phase = match step.phase {
                Phase::Caches => "build caches",
                Phase::Docker => "Docker",
                Phase::Home => "your caches and temp files",
                Phase::System => "system caches, packages and logs",
                Phase::Worktrees => "worktrees",
            };
            format!("Scanning {phase} ({}/{})", step.done + 1, step.total.max(1))
        }
        State::Removing {
            command,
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
            let command = command
                .as_deref()
                .map(|command| format!(", running: {}", printable(command)))
                .unwrap_or_default();
            format!("{part} {done} of {total} done{current}{command}")
        }
        State::Starting {
            device,
            requested_by,
            starts_in,
        } => match requested_by {
            StartedBy::Auto => {
                format!("An automatic clean up starts in {starts_in} s unless cancelled")
            }
            StartedBy::Desktop | StartedBy::Phone => format!(
                "A clean up from {} starts in {starts_in} s unless cancelled",
                printable(device)
            ),
        },
        State::Failed { message, reason } => {
            let why = reason.why();
            match message {
                Some(message) => format!(
                    "Clean up has nothing to show: {why}: {}",
                    printable(message)
                ),
                None => format!("Clean up has nothing to show: {why}"),
            }
        }
        State::Report {
            last_removal,
            report: found,
        } => report(found, last_removal.as_deref()),
    }
}
