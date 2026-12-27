//! An SSH device's scan as the drawer lists it: its two groups, what its
//! scan refused or could not tell, the line for what is not offered there,
//! and its home folder's free space. Pure, so each is tested without a
//! window.
use super::super::{
    pick::Listing,
    reasons,
    rows::{self, Group, Kind, Line, Total},
};
use crate::{
    cleanup::{
        DockerPin, DockerSkipped, Item, Overview, Reason, RemoteDeviceId, RemoteFailure,
        RemoteItem, RemoteScanned, RemoteWhy, RemoveError, Skipped, Target, remote_offered,
    },
    disks::Mount,
    i18n::{tr, trf},
};
use std::path::PathBuf;

/// What an SSH device's scan found, as its job hands it to the drawer.
#[derive(Debug)]
pub(in super::super) struct Device {
    host: String,
    scanned: RemoteScanned,
}

impl Device {
    pub(in super::super) fn new(host: String, scanned: RemoteScanned) -> Self {
        Self { host, scanned }
    }

    /// The scan's free space, before any removal.
    pub(in super::super) fn mounts(&self) -> Vec<Mount> {
        mounts(&self.host, self.scanned.free_kib)
    }

    /// The drawer's list of it.
    pub(in super::super) fn listing(self) -> Listing {
        let Self { host, scanned } = self;
        let RemoteScanned {
            device_id,
            docker,
            docker_skipped,
            free_kib,
            items,
            ps_unsupported,
            refused,
        } = scanned;
        let items = remote_offered(items);
        let mut groups = vec![dev_caches(&items, ps_unsupported, &refused)];
        groups.push(docker_group(&items, docker_skipped));
        if device_id.is_none() {
            unidentified(&mut groups);
        }
        let overview = Overview::of_device(&host, items.is_empty());
        let shown = Shown {
            device_id,
            docker,
            free_kib,
            host,
        };
        Listing::of(groups, items, overview, Some(shown))
    }
}

/// What a listing of an SSH device's scan keeps besides its lines.
#[derive(Debug)]
pub(in super::super) struct Shown {
    /// The id the device named itself by, which its removal must match.
    pub(in super::super) device_id: Option<RemoteDeviceId>,
    /// The daemon its Docker items were found on, which removal pins.
    pub(in super::super) docker: Option<DockerPin>,
    /// Free KiB in its home folder's file system, when `df` told.
    pub(in super::super) free_kib: Option<u64>,
    pub(in super::super) host: String,
}

impl Shown {
    /// "X free in the home folder on host", when the scan's `df` told.
    pub(in super::super) fn free_text(&self) -> Option<String> {
        let free = rows::bytes_text(self.free_kib?.saturating_mul(1024));
        Some(trf(
            "{} free in the home folder on {}",
            &[&free, &self.host],
        ))
    }

    /// Its home folder's free space as a disk the report compares.
    pub(in super::super) fn mounts(&self, free_kib: Option<u64>) -> Vec<Mount> {
        mounts(&self.host, free_kib)
    }
}

/// `host`'s home folder with `free_kib` free; nothing when `df` told
/// nothing, so no figure of this machine's stands in for it.
fn mounts(host: &str, free_kib: Option<u64>) -> Vec<Mount> {
    free_kib
        .map(|kib| Mount {
            available: kib.saturating_mul(1024),
            file_system: String::new(),
            mount_point: PathBuf::from(format!("{host}:~")),
            name: format!("{host}:~"),
            total: 0,
        })
        .into_iter()
        .collect()
}

/// What an SSH device is never offered for yet.
pub(in super::super) fn unavailable_text() -> &'static str {
    tr(
        "Not available on SSH devices yet: worktrees, project build caches, logs, Trash, temp files, app and IDE caches, system items.",
    )
}

fn why_text(why: RemoteWhy) -> &'static str {
    match why {
        RemoteWhy::Failed => tr("a check could not run"),
        RemoteWhy::Home => tr("it is the home folder or holds it"),
        RemoteWhy::Marker => tr("the file that marks it as the tool's cache is missing"),
        RemoteWhy::Mount => tr("something is mounted at or in it"),
        RemoteWhy::Name => tr("its name holds a character that cannot be checked safely"),
        RemoteWhy::Open => tr("a terminal pane is open in it"),
        RemoteWhy::Owner => tr("another user owns it"),
        RemoteWhy::Symlink => tr("it, or a folder on the way to it, is a link"),
    }
}

fn line(index: usize, item: &Item, found: &RemoteItem) -> Line {
    let busy = matches!(found, RemoteItem::DevCache { busy: true, .. });
    Line {
        label: rows::label(item.target()),
        open: false,
        reason: busy.then(|| tr("A program that uses it is running").to_owned()),
        size: Some(rows::bounded(found.size().bytes, true, true)),
        // The removal refuses a busy cache before sending it, so it is only
        // listed: what the dialog names is exactly what goes to the device.
        item: (!busy).then_some(index),
        lock: false,
    }
}

/// A device that could not say which it is cannot be pinned, so its
/// removal refuses before sending: its lines are only listed.
fn unidentified(groups: &mut [Group]) {
    for group in groups.iter_mut() {
        for line in &mut group.lines {
            line.item = None;
        }
    }
    if let Some(group) = groups.first_mut() {
        group.notes.insert(
            0,
            tr("This device cannot be identified, so removal is unavailable.").to_owned(),
        );
    }
}

fn dev_caches(
    items: &[Item],
    ps_unsupported: bool,
    refused: &[crate::cleanup::RemoteRefused],
) -> Group {
    let mut total = Total::default();
    let mut lines = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if let Target::Remote(found @ RemoteItem::DevCache { .. }) = item.target() {
            total.add(Some(crate::cleanup::CacheSize::AtLeast(found.size().bytes)));
            lines.push(line(index, item, found));
        }
    }
    let mut notes = Vec::new();
    if ps_unsupported {
        notes.push(
            tr("This device's ps cannot list programs, so every cache counts as in use and cannot be ticked.")
                .to_owned(),
        );
    }
    notes.extend(refused.iter().map(|refused| {
        trf(
            "Not offered: {} ({})",
            &[&refused.row, &why_text(refused.why)],
        )
    }));
    Group {
        kind: Kind::DevCaches,
        lines,
        more: 0,
        notes,
        total: Some(total),
    }
}

fn docker_group(items: &[Item], skipped: Option<DockerSkipped>) -> Group {
    let mut total = Total::default();
    let mut lines = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if let Target::Remote(found @ (RemoteItem::Image { .. } | RemoteItem::BuildCache { .. })) =
            item.target()
        {
            total.add(Some(crate::cleanup::CacheSize::AtLeast(found.size().bytes)));
            lines.push(line(index, item, found));
        }
    }
    let note = skipped.map(|skipped| match skipped {
        DockerSkipped::Down => {
            tr("Docker on this device is not running or does not answer.").to_owned()
        }
        DockerSkipped::Elsewhere => {
            tr("Docker on this device talks to another machine's daemon, so it is left alone.")
                .to_owned()
        }
    });
    Group {
        kind: Kind::Docker,
        total: (skipped.is_none()).then_some(total),
        lines,
        more: 0,
        notes: note.into_iter().collect(),
    }
}

/// Whether the SSH device may have removed it: neither removed nor left.
fn unconfirmed(reason: &Reason) -> bool {
    matches!(
        reason,
        Reason::Failed(RemoveError::Remote(RemoteFailure::Unconfirmed))
    )
}

/// Items by name, each with why it stayed.
type Lines = Vec<(String, String)>;

/// `skipped` as the report lists it, items left for a reason first and then
/// those the SSH device may or may not have removed, which a run's record
/// counts neither as removed nor as left.
pub(in super::super) fn split_unconfirmed(skipped: &[Skipped]) -> (Lines, Lines) {
    let lines = |unsure: bool| {
        skipped
            .iter()
            .filter(|skipped| unconfirmed(&skipped.reason) == unsure)
            .map(|skipped| {
                (
                    rows::label(skipped.item.target()),
                    reasons::text(&skipped.reason),
                )
            })
            .collect()
    };
    (lines(false), lines(true))
}
