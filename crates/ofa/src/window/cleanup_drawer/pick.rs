//! What the user ticked in a finished scan, and what ticking it would free.
//! Pure, so the defaults and the totals are tested without a window.
use super::rows::{self, Kind};
use crate::cleanup::{
    AiCandidate, CacheSize, FreedGroup, Item, Overview, RemoteItem, Report, Target, Why,
    auto::Allowance, clip,
};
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
    /// The SSH device it lists, None for this machine.
    remote: Option<super::remote::Shown>,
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
/// volumes, a venv), lies outside a Herdr checkout or a repository, or only
/// tidies Git is not.
pub(super) fn ticked_by_default(target: &Target, open: bool) -> bool {
    match target {
        Target::BuildCache { .. } | Target::Image { .. } => true,
        // The device's scan never offers what a pane is in; a cache a
        // program uses starts unticked, as here.
        Target::Remote(item) => !matches!(item, RemoteItem::DevCache { busy: true, .. }),
        Target::Cache(cache) => !open && cache.safe(),
        Target::Workspace(_) => !open,
        Target::Container { .. } | Target::Prune(_) | Target::Volume { .. } => false,
        Target::Home(entry) => entry.ticked,
        // Only a stack whose folder is gone, outside a Git checkout a
        // branch switch could bring it back in, with no pane in it, and
        // quiet: a moved or unmounted folder can leave a stack in use.
        Target::Running { unit, .. } => {
            !open
                && unit.why.contains(&Why::Idle)
                && unit.why.contains(&Why::Orphaned {
                    in_work_tree: false,
                })
        }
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
        // A stop frees nothing it can measure.
        Target::Prune(_) | Target::Running { .. } => Size::default(),
        // Up to for a cache, at least for Docker's: either way not exact.
        Target::Remote(item) => sized(Some(item.size().bytes)),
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
        Self::of(groups, items, overview, None)
    }

    /// `groups` over `items`, as drawn, each line ticked by default or not.
    pub(super) fn of(
        groups: Vec<rows::Group>,
        items: Vec<Item>,
        overview: Overview,
        remote: Option<super::remote::Shown>,
    ) -> Self {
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
            remote,
            ticked,
        }
    }

    /// The SSH device its scan ran on, None for this machine.
    pub(super) fn device(&self) -> Option<&super::remote::Shown> {
        self.remote.as_ref()
    }

    /// A running program uses a cache the SSH device offered, as all of
    /// them when its `ps` could not list programs.
    pub(super) fn device_in_use(&self) -> bool {
        self.items.iter().any(|found| {
            matches!(
                found.target(),
                Target::Remote(RemoteItem::DevCache { busy: true, .. })
            )
        })
    }

    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(super) fn overview(&self) -> &Overview {
        &self.overview
    }

    pub(super) fn is_ticked(&self, item: usize) -> bool {
        self.ticked.contains(&item)
    }

    /// The ticked items' indices, in order.
    pub(super) fn ticks(&self) -> Vec<usize> {
        let mut ticks: Vec<usize> = self.ticked.iter().copied().collect();
        ticks.sort_unstable();
        ticks
    }

    /// Every item, by the index its lines name.
    pub(super) fn items(&self) -> &[Item] {
        &self.items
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
        if !self.ticked.remove(&item) && self.may_tick(item) {
            self.ticked.insert(item);
        }
    }

    /// Whether `item` may be ticked at all. An SSH device's busy cache, and
    /// every item of a device that could not say which it is, is only
    /// listed: its removal refuses it before sending, so nothing ticks it
    /// into the dialog.
    fn may_tick(&self, item: usize) -> bool {
        let unidentified = self
            .remote
            .as_ref()
            .is_some_and(|shown| shown.device_id.is_none());
        self.items
            .get(item)
            .is_some_and(|found| match found.target() {
                Target::Remote(RemoteItem::DevCache { busy: true, .. }) => false,
                Target::Remote(_) => !unidentified,
                _ => true,
            })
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
            // A venv or an artifact outside a repository may hold work.
            Target::Cache(cache) => cache.safe(),
            Target::Home(entry) => entry.ticked,
            // Stopping is chosen one unit at a time.
            Target::Running { .. } | Target::System(_) => false,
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

    /// The ticked running units, for the confirmation to name: each one's
    /// name, container count, and its folder when that is gone.
    pub(super) fn running_chosen(&self) -> Vec<(String, usize, Option<String>)> {
        self.chosen_targets()
            .filter_map(|target| {
                let Target::Running { unit, .. } = target else {
                    return None;
                };
                let orphaned = unit
                    .why
                    .iter()
                    .any(|why| matches!(why, Why::Orphaned { .. }));
                // The daemon's label is untrusted: no control or bidi
                // character may disguise the folder being confirmed.
                let gone = unit
                    .unit
                    .working_dir
                    .as_deref()
                    .filter(|_| orphaned)
                    .map(|dir| clip(&crate::pull_request::clean(dir)));
                Some((unit.name().to_owned(), unit.unit.containers.len(), gone))
            })
            .collect()
    }

    pub(super) fn any_chosen(&self) -> bool {
        !self.ticked.is_empty()
    }

    /// How many removable items the scan offered.
    pub(super) fn item_count(&self) -> usize {
        self.items.len()
    }

    pub(super) fn chosen_count(&self) -> usize {
        self.ticked.len()
    }

    pub(super) fn total_size(&self) -> Size {
        let mut size = Size::default();
        for item in &self.items {
            size.add(size_of(item.target()));
        }
        size
    }

    pub(super) fn group_shares(&self) -> Vec<(Kind, f32)> {
        let mut by_kind: Vec<(Kind, u64)> = Kind::ALL
            .iter()
            .copied()
            .filter_map(|kind| {
                let bytes: u64 = self
                    .all_members(kind)
                    .map(|idx| size_of(self.items[idx].target()).bytes)
                    .sum();
                (bytes > 0).then_some((kind, bytes))
            })
            .collect();
        let total: u64 = by_kind.iter().map(|(_, b)| *b).sum();
        if total == 0 {
            by_kind.clear();
            return Vec::new();
        }
        by_kind
            .into_iter()
            .map(|(kind, bytes)| (kind, (bytes as f64 / total as f64) as f32))
            .collect()
    }

    pub(super) fn group_chosen_counts(&self, kind: Kind) -> (usize, usize) {
        let mut total = 0usize;
        let mut chosen = 0usize;
        for item in self.all_members(kind) {
            total += 1;
            if self.is_ticked(item) {
                chosen += 1;
            }
        }
        (chosen, total)
    }

    pub(super) fn apply_ticks(&mut self, indices: &[usize]) {
        let next: HashSet<usize> = indices
            .iter()
            .copied()
            .filter(|&idx| self.may_tick(idx))
            .collect();
        self.ticked = next;
    }

    pub(super) fn clear_ticks(&mut self) {
        self.ticked.clear();
    }

    pub(super) fn has_system_items(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item.target(), Target::System(_)))
    }

    pub(super) fn has_chosen_system_items(&self) -> bool {
        self.chosen_targets()
            .any(|target| matches!(target, Target::System(_)))
    }

    /// The lines an AI pick chooses from; `allowance` decides which it may
    /// choose, the drawer's rule or an automatic run's.
    pub(super) fn ai_candidates(
        &self,
        phone_eligible_ids: Option<&HashSet<usize>>,
        allowance: Allowance,
    ) -> Vec<AiCandidate> {
        let mut candidates = Vec::new();
        for group in &self.groups {
            for line in &group.lines {
                let Some(idx) = line.item else {
                    continue;
                };
                let Some(item) = self.items.get(idx) else {
                    continue;
                };
                let target = item.target();
                let group_name = match FreedGroup::of(target) {
                    FreedGroup::Worktrees => "worktrees",
                    FreedGroup::Caches => "caches",
                    FreedGroup::Docker => "docker",
                    FreedGroup::DevCaches => "dev_caches",
                    FreedGroup::AppCaches => "app_caches",
                    FreedGroup::TempFiles => "temp_files",
                    FreedGroup::Logs => "logs",
                    FreedGroup::IdeCaches => "ide_caches",
                    FreedGroup::System(_) => "system",
                };
                let phone_eligible = phone_eligible_ids.is_some_and(|set| set.contains(&idx));
                candidates.push(AiCandidate {
                    index: idx,
                    group: group_name,
                    label: line.label.clone(),
                    bytes: size_of(target).bytes,
                    safe_auto: allowance.permits(target, line.open),
                    default_ticked: ticked_by_default(target, line.open),
                    phone_eligible,
                    system: matches!(target, Target::System(_)),
                    open: line.open,
                    reason: line.reason.clone(),
                });
            }
        }
        candidates
    }
}
