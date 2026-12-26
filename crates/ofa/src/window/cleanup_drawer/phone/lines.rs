//! The lines a phone is shown and the ids it may send back. One list
//! decides both, so a line the phone may tick is exactly one it may remove.
//! Pure, so the caps and refusals are tested without a window.
use super::super::{pick::Listing, rows::Kind};
use crate::cleanup::{
    FreedGroup, Item, ItemKind, MAX_ENTRY_LINES, MAX_LINES, MAX_PHONE_IDS, PhoneLine, PhoneRefusal,
    Size, Target, clip,
};
use std::collections::{BTreeMap, BTreeSet};

/// Whether a phone may remove `target`: never what asks for the
/// administrator's password, a running container to stop, what may hold
/// data (volumes, containers, a venv, a snap revision's data), an artifact
/// outside a repository, or a worktree a pane is `open` in.
pub(in super::super) fn from_phone(target: &Target, open: bool) -> bool {
    // Every variant named, so a new kind of item must be decided here.
    match target {
        Target::BuildCache { .. } | Target::Image { .. } | Target::Prune(_) => true,
        Target::Cache(cache) => cache.phone_ok(),
        Target::Home(entry) => entry.kind != ItemKind::SnapUserData,
        // The phone never causes a deletion on an SSH device (user
        // decision 2026-12-26).
        Target::Container { .. }
        | Target::Remote(_)
        | Target::Running { .. }
        | Target::System(_)
        | Target::Volume { .. } => false,
        Target::Workspace(_) => !open,
    }
}

/// The lines a phone is shown, at most Overview's caps per report group,
/// and how many each group leaves to the computer.
pub(in super::super) fn offered(
    listing: &Listing,
) -> (Vec<PhoneLine>, BTreeMap<FreedGroup, usize>) {
    let mut lines = Vec::new();
    let mut more: BTreeMap<FreedGroup, usize> = BTreeMap::new();
    for group in &listing.groups {
        let mut items: Vec<_> = group
            .lines
            .iter()
            .filter_map(|line| {
                let id = line.item?;
                Some((line, id, listing.item(id)?))
            })
            .collect();
        // The drawer's first line, taken before the sort below.
        let first = items
            .first()
            .map(|(_, _, item)| FreedGroup::of(item.target()));
        // Largest first where Overview sorts too, so the cap hides the
        // smallest; stable, so equal lines keep the drawer's order.
        if !matches!(group.kind, Kind::Docker | Kind::Worktrees) {
            items.sort_by_key(|(_, id, _)| std::cmp::Reverse(listing.item_size(*id).bytes));
        }
        let mut shown: BTreeMap<FreedGroup, usize> = BTreeMap::new();
        for (line, id, item) in items {
            let target = item.target();
            let freed = FreedGroup::of(target);
            // Each report group has its own cap: the home drawer groups
            // hold several, so a small one such as Logs keeps its lines.
            let cap = match Kind::of(freed) {
                Kind::Caches | Kind::Docker | Kind::Worktrees => MAX_LINES,
                Kind::AppCaches
                | Kind::DevCaches
                | Kind::Ide
                | Kind::Logs
                | Kind::System
                | Kind::TempFiles => MAX_ENTRY_LINES,
            };
            let count = shown.entry(freed).or_default();
            if *count == cap {
                *more.entry(freed).or_default() += 1;
                continue;
            }
            *count += 1;
            let phone = from_phone(target, line.open);
            let size = listing.item_size(id);
            lines.push(PhoneLine {
                group: freed,
                id,
                kind: ItemKind::of(target),
                name: clip(&line.label),
                phone,
                size: Size {
                    bytes: size.bytes,
                    exact: !size.inexact,
                },
                ticked: phone && listing.is_ticked(id),
            });
        }
        // The scan's own cap: no line names these, so they count under
        // the group's lines, or the first report group its kind draws.
        let key = first.or_else(|| FreedGroup::all().find(|freed| Kind::of(*freed) == group.kind));
        if group.more > 0
            && let Some(key) = key
        {
            *more.entry(key).or_default() += group.more;
        }
    }
    (lines, more)
}

/// The items `ids` name, in the scan's order, or why the whole request is
/// refused: any id not among the lines `offered` gives the phone, or one
/// only the computer may remove.
pub(in super::super) fn picked(
    listing: &Listing,
    ids: &[usize],
) -> Result<Vec<Item>, PhoneRefusal> {
    if ids.is_empty() {
        return Err(PhoneRefusal::Empty);
    }
    if ids.len() > MAX_PHONE_IDS {
        return Err(PhoneRefusal::TooMany(ids.len()));
    }
    let (lines, _) = offered(listing);
    let wanted: BTreeSet<usize> = ids.iter().copied().collect();
    for id in &wanted {
        let line = lines
            .iter()
            .find(|line| line.id == *id)
            .ok_or(PhoneRefusal::Unknown(*id))?;
        if !line.phone {
            return Err(match line.kind {
                ItemKind::Workspace => PhoneRefusal::Workspace(line.name.clone()),
                _ => PhoneRefusal::ComputerOnly(line.name.clone()),
            });
        }
    }
    wanted
        .iter()
        .map(|id| listing.item(*id).cloned().ok_or(PhoneRefusal::Unknown(*id)))
        .collect()
}
