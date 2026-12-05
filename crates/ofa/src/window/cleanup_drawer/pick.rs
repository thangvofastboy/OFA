//! What the user ticked in a finished scan, and what ticking it would free.
//! Pure, so the defaults and the totals are tested without a window.
use super::rows::{self, Kind};
use crate::cleanup::{CacheSize, Item, Overview, Report, Target};
use std::{collections::HashSet, path::PathBuf};

/// A scan's groups with the items they can remove and which are ticked.
pub(super) struct Listing {
    pub(super) groups: Vec<rows::Group>,
    /// `Report::items`, which a line's `item` indexes.
    items: Vec<Item>,
    /// The report as the command line reads it, kept because the report
    /// itself is not.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    overview: Overview,
    ticked: HashSet<usize>,
}

/// What a selection would free; `exact` is false for sizes Docker reports,
/// which share layers, or that were only a lower bound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Size {
    pub(super) bytes: u64,
    pub(super) inexact: bool,
}

impl Size {
    pub(super) fn add(&mut self, other: Self) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.inexact = self.inexact || other.inexact;
    }

    pub(super) fn text(self) -> String {
        let text = rows::bytes_text(self.bytes);
        if self.inexact {
            format!("\u{2248} {text}")
        } else {
            text
        }
    }
}

/// Whether a scan's `target` starts ticked: what is rebuilt or merged is,
/// unless it is in an open checkout; what may hold data (containers,
/// volumes) or only tidies Git is not.
fn ticked_by_default(target: &Target, open: bool) -> bool {
    match target {
        Target::BuildCache { .. } | Target::Image { .. } => true,
        Target::Cache(_) | Target::Workspace(_) => !open,
        Target::Container { .. } | Target::Prune(_) | Target::Volume { .. } => false,
        Target::Home(entry) => entry.ticked,
        // Each asks for the administrator's password: the user picks them.
        Target::System(_) => false,
    }
}

/// The bytes removing `target` frees, as the scan sized it.
fn size_of(target: &Target) -> Size {
    let sized = |bytes: Option<u64>| Size {
        bytes: bytes.unwrap_or_default(),
        inexact: true,
    };
    match target {
        Target::BuildCache { size, .. } => sized(Some(*size)),
        Target::Cache(cache) => Size {
            bytes: cache.size.bytes(),
            inexact: !matches!(cache.size, CacheSize::Exact(_)),
        },
        Target::Container { .. } => sized(None),
        // Up to: another hard link may keep a file's blocks.
        Target::Home(entry) => sized(Some(entry.size.bytes())),
        Target::Image { image, .. } => sized(image.size),
        Target::Prune(_) => Size::default(),
        Target::System(entry) => entry.size().map_or_else(
            || sized(None),
            |size| Size {
                bytes: size.bytes,
                inexact: !size.exact,
            },
        ),
        Target::Volume { volume, .. } => sized(volume.size),
        Target::Workspace(tree) => workspace_size(tree.size),
    }
}

/// What a workspace worktree frees, once the daemon removed it.
pub(super) fn workspace_size(size: Option<CacheSize>) -> Size {
    Size {
        bytes: size.map(CacheSize::bytes).unwrap_or_default(),
        inexact: !matches!(size, Some(CacheSize::Exact(_))),
    }
}

impl Listing {
    pub(super) fn new(report: &Report, open: &[PathBuf]) -> Self {
        let items = report.items();
        let overview = Overview::new(report, open);
        let groups = rows::groups_of(report, open, &items, &overview.system_notes);
        let ticked = groups
            .iter()
            .flat_map(|group| &group.lines)
            .filter_map(|line| {
                let index = line.item?;
                ticked_by_default(items[index].target(), line.open).then_some(index)
            })
            .collect();
        Self {
            groups,
            items,
            overview,
            ticked,
        }
    }

    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(super) fn overview(&self) -> &Overview {
        &self.overview
    }

    pub(super) fn is_ticked(&self, item: usize) -> bool {
        self.ticked.contains(&item)
    }

    /// The removable item at `index`, as a line's `item` names it.
    pub(super) fn item(&self, index: usize) -> Option<&Item> {
        self.items.get(index)
    }

    /// What removing the item at `index` frees, as the scan sized it.
    pub(super) fn item_size(&self, index: usize) -> Size {
        self.items
            .get(index)
            .map(|item| size_of(item.target()))
            .unwrap_or_default()
    }

    pub(super) fn toggle(&mut self, item: usize) {
        if !self.ticked.remove(&item) {
            self.ticked.insert(item);
        }
    }

    /// The removable items of `kind`'s group.
    fn all_members(&self, kind: Kind) -> impl Iterator<Item = usize> + '_ {
        self.groups
            .iter()
            .filter(move |group| group.kind == kind)
            .flat_map(|group| group.lines.iter().filter_map(|line| line.item))
    }

    /// The items of `kind`'s group that ticking the group ticks.
    fn members(&self, kind: Kind) -> impl Iterator<Item = usize> + '_ {
        self.all_members(kind)
            .filter(|item| self.bulk_tickable(*item))
    }

    /// Whether ticking a whole group may tick `item`. What starts unticked
    /// because it may hold something wanted (unknown cache folders, the
    /// Trash, temp files, a cache whose tool runs) and what asks for the
    /// administrator's password is ticked one at a time.
    fn bulk_tickable(&self, item: usize) -> bool {
        match self.items[item].target() {
            Target::Home(entry) => entry.ticked,
            Target::System(_) => false,
            _ => true,
        }
    }

    /// Whether every item of the group is ticked; a group with none is not.
    pub(super) fn group_ticked(&self, kind: Kind) -> bool {
        let mut members = self.members(kind).peekable();
        members.peek().is_some() && members.all(|item| self.is_ticked(item))
    }

    pub(super) fn has_items(&self, kind: Kind) -> bool {
        self.members(kind).next().is_some()
    }

    /// Ticks what a group tick may tick, or clears the whole group when that
    /// is all ticked.
    pub(super) fn toggle_group(&mut self, kind: Kind) {
        if self.group_ticked(kind) {
            // Clearing leaves nothing of the group ticked, hand-ticked too.
            let all: Vec<usize> = self.all_members(kind).collect();
            for item in all {
                self.ticked.remove(&item);
            }
        } else {
            let members: Vec<usize> = self.members(kind).collect();
            self.ticked.extend(members);
        }
    }

    /// The ticked items, in the scan's order.
    pub(super) fn chosen(&self) -> Vec<Item> {
        self.items
            .iter()
            .enumerate()
            .filter(|(index, _)| self.is_ticked(*index))
            .map(|(_, item)| item.clone())
            .collect()
    }

    pub(super) fn chosen_size(&self) -> Size {
        let mut size = Size::default();
        for target in self.chosen_targets() {
            size.add(size_of(target));
        }
        size
    }

    fn chosen_targets(&self) -> impl Iterator<Item = &Target> {
        self.items
            .iter()
            .enumerate()
            .filter(|(index, _)| self.is_ticked(*index))
            .map(|(_, item)| item.target())
    }

    /// How many ticked items each group holds, for the confirmation.
    pub(super) fn chosen_counts(&self) -> Vec<(Kind, usize)> {
        let counts = |kind| {
            self.all_members(kind)
                .filter(|item| self.is_ticked(*item))
                .count()
        };
        Kind::ALL
            .iter()
            .copied()
            .map(|kind| (kind, counts(kind)))
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    pub(super) fn volume_chosen(&self) -> bool {
        self.chosen_targets()
            .any(|target| matches!(target, Target::Volume { .. }))
    }

    pub(super) fn any_chosen(&self) -> bool {
        !self.ticked.is_empty()
    }
}
