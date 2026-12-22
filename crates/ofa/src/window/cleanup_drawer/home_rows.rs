//! The lines of the home groups (the user's own caches, Trash and temp
//! files) and of the system group (what only the administrator can clean).
use super::rows::{Group, Kind, Line, Total, claim, of_kind, size_text, up_to};
use crate::{
    cleanup::{
        CacheSize, HomeEntry, HomeScope, Item, ItemKind, PLAYWRIGHT_BROWSERS, PNPM_STORE, Report,
        SystemEntry, SystemNote, SystemPart, Target, clip,
    },
    i18n::{tr, trf},
};

/// What a home entry is called: its tool or folder, or the path of a temp
/// entry; the home folder's Trash has no name of its own, and another
/// mount's is named by that mount.
pub(super) fn home_label(entry: &HomeEntry) -> String {
    match entry.kind {
        ItemKind::Trash if entry.name.is_empty() => tr("Trash").to_owned(),
        ItemKind::Trash => trf("Trash on {}", &[&entry.name]),
        _ => entry.name.clone(),
    }
}

fn home_reason(entry: &HomeEntry) -> Option<&'static str> {
    match entry.scope {
        HomeScope::OldFiles => Some(tr("Only files older than a week")),
        HomeScope::OldRevision => Some(tr("Data of a revision no longer installed")),
        HomeScope::Temp => Some(tr("Untouched for over a week")),
        HomeScope::Toolchain => Some(tr("Not the default toolchain; a project may pin it")),
        HomeScope::Trash if entry.name.is_empty() => Some(tr("Everything you moved to the Trash")),
        HomeScope::Trash => Some(tr("Everything you moved to the Trash there")),
        HomeScope::Whole => match entry.name.as_str() {
            PNPM_STORE => Some(tr("Installed packages keep their files")),
            PLAYWRIGHT_BROWSERS => Some(tr("Downloaded again when tests need them")),
            _ => None,
        },
    }
}

/// The five home groups, in display order. The scan's entries are read once,
/// in its order, which is the order of their items; each line goes to its
/// kind's group. An entry of no home kind goes to the first group, so it
/// keeps its checkbox.
pub(super) fn home(report: &Report, items: &[Item]) -> Vec<Group> {
    const KINDS: &[Kind] = &[
        Kind::DevCaches,
        Kind::AppCaches,
        Kind::TempFiles,
        Kind::Logs,
        Kind::Ide,
    ];
    let found = &report.home;
    let mut claimed = of_kind(items, |target| matches!(target, Target::Home(_)));
    let mut groups: Vec<Group> = KINDS
        .iter()
        .copied()
        .map(|kind| Group {
            kind,
            lines: Vec::new(),
            more: 0,
            notes: Vec::new(),
            total: None,
        })
        .collect();
    for entry in &found.found {
        let slot = KINDS
            .iter()
            .position(|kind| Kind::of(entry.kind.into()) == *kind)
            .unwrap_or(0);
        let group = &mut groups[slot];
        let total = group.total.get_or_insert(Total {
            up_to: true,
            ..Total::default()
        });
        total.add(Some(entry.size));
        let unread = found.incomplete.contains(&entry.path);
        total.at_least |= unread;
        if unread {
            group
                .notes
                .push(trf("Not scanned in full: {}", &[&entry.path.display()]));
        }
        group.lines.push(Line {
            label: home_label(entry),
            reason: home_reason(entry).map(str::to_owned),
            size: size_text(Some(entry.size)).map(|text| inexact(&text, entry.size)),
            item: claim(
                &mut claimed,
                items,
                |target| matches!(target, Target::Home(e) if e == entry),
            ),
            ..Line::default()
        });
    }
    // What is about the roots, not one entry, is said once, over the first
    // group that has lines (the first, when none has).
    let mut roots: Vec<String> = found
        .failed
        .iter()
        .map(|error| {
            trf(
                "Could not scan your folders: {}",
                &[&clip(&error.to_string())],
            )
        })
        .collect();
    roots.extend(
        found
            .incomplete
            .iter()
            .filter(|path| !found.found.iter().any(|entry| &entry.path == *path))
            .map(|path| trf("Not scanned in full: {}", &[&path.display()])),
    );
    let top = groups
        .iter()
        .position(|group| !group.lines.is_empty())
        .unwrap_or(0);
    groups[top].notes.splice(0..0, roots);
    groups
}

/// A size read as an upper bound: another hard link may keep some of it.
fn inexact(text: &str, size: CacheSize) -> String {
    match size {
        CacheSize::Exact(_) => up_to(text),
        CacheSize::AtLeast(_) => text.to_owned(),
    }
}

pub(super) fn part_title(part: SystemPart) -> &'static str {
    match part {
        SystemPart::AptCache => tr("Apt package cache"),
        SystemPart::Packages => tr("Unused packages and old kernels"),
        SystemPart::Snaps => tr("Old snap revisions"),
        SystemPart::Journal => tr("System journal"),
        SystemPart::RotatedLogs => tr("Rotated system logs"),
        SystemPart::CrashReports => tr("Crash reports"),
        SystemPart::Coredumps => tr("Core dumps"),
        SystemPart::SnapdCache => tr("Snap download cache"),
    }
}

fn note_text(note: &SystemNote) -> String {
    match note {
        SystemNote::Failed { detail, part } => trf(
            "{}: could not be read ({})",
            &[&part_title(*part), &clip(detail)],
        ),
        SystemNote::MissingProgram { part, program } => trf(
            "{}: needs {}, which is not installed",
            &[&part_title(*part), program],
        ),
        SystemNote::NotLinux { part } => trf("{}: only available on Linux", &[&part_title(*part)]),
    }
}

/// What a system entry is called, in its line and in the result.
pub(super) fn system_label(entry: &SystemEntry) -> String {
    match entry {
        SystemEntry::AptCache(_) => tr("Apt package cache").to_owned(),
        SystemEntry::Journal(_) => tr("System journal").to_owned(),
        SystemEntry::Package(package) => package.name.clone(),
        SystemEntry::Snap(snap) => trf("{} revision {}", &[&snap.name, &snap.revision]),
        SystemEntry::Sweep { part, .. } => part_title(*part).to_owned(),
    }
}

/// What a sweep's line says beside its title, where the title alone could
/// mislead.
fn sweep_reason(part: SystemPart) -> Option<&'static str> {
    match part {
        SystemPart::RotatedLogs => Some(tr(
            "Old compressed and numbered log files; current logs stay",
        )),
        SystemPart::SnapdCache => Some(tr("Only snapd can read it")),
        _ => None,
    }
}

fn system_line(entry: &SystemEntry) -> (Line, Option<CacheSize>) {
    let (reason, size, bound) = match entry {
        SystemEntry::AptCache(size) => (
            Some(tr("Downloaded packages, fetched again when needed")),
            size_text(Some(*size)),
            Some(*size),
        ),
        SystemEntry::Journal(bytes) => (
            Some(tr("Archived journal files; the active ones stay")),
            Some(up_to(&super::rows::bytes_text(*bytes))),
            None,
        ),
        SystemEntry::Package(package) if package.kernel => (Some(tr("Old kernel")), None, None),
        SystemEntry::Package(_) => (Some(tr("No longer needed")), None, None),
        SystemEntry::Snap(snap) => (
            Some(tr("Old revision; the active one stays")),
            snap.size.map(super::rows::bytes_text),
            snap.size.map(CacheSize::Exact),
        ),
        SystemEntry::Sweep { part, size, .. } => (sweep_reason(*part), size_text(*size), *size),
    };
    let line = Line {
        label: system_label(entry),
        lock: true,
        reason: reason.map(str::to_owned),
        size,
        ..Line::default()
    };
    (line, bound)
}

/// The group of what asks for the administrator's password. `notes` are
/// the overview's: groups that cannot be used here or whose preview failed.
pub(super) fn system(report: &Report, items: &[Item], notes: &[SystemNote]) -> Group {
    let found = &report.system;
    let mut claimed = of_kind(items, |target| matches!(target, Target::System(_)));
    let mut total = Total::default();
    let mut lines = Vec::new();
    for entry in &found.found {
        let (mut line, bound) = system_line(entry);
        match entry {
            // The journal's size is an upper bound, and a package has none.
            SystemEntry::Journal(bytes) => {
                total.add(Some(CacheSize::Exact(*bytes)));
                total.up_to = true;
            }
            SystemEntry::Package(_) => total.add(None),
            _ => total.add(bound),
        }
        line.item = claim(
            &mut claimed,
            items,
            |target| matches!(target, Target::System(e) if e == entry),
        );
        lines.push(line);
    }
    let more = found.more();
    total.at_least |= more > 0 || !notes.is_empty();
    let mut texts: Vec<String> = Vec::new();
    if !lines.is_empty() {
        texts.push(tr("Asks for the administrator password, once per command").to_owned());
    }
    if !notes.is_empty()
        && notes
            .iter()
            .all(|note| matches!(note, SystemNote::NotLinux { .. }))
    {
        texts.push(tr("Only available on Linux").to_owned());
    } else {
        texts.extend(notes.iter().map(note_text));
    }
    Group {
        kind: Kind::System,
        total: (!lines.is_empty()).then_some(total),
        lines,
        more,
        notes: texts,
    }
}
