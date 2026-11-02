//! The order the process list shows its rows in: the tree as the OS listed
//! it, or each parent's children sorted by a column, as System Monitor does,
//! with the children of a collapsed parent left out. A filter keeps the rows
//! that match it and the parents above them, unfolded, so the tree holds.
use crate::processes::{Identity, Row};
use std::collections::HashSet;

/// The column the list is sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Column {
    /// The tree as listed: oldest sibling first.
    #[default]
    Tree,
    Name,
    Pid,
    Cpu,
    Memory,
}

/// The list's sort: a column and its direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sort {
    pub(crate) column: Column,
    pub(crate) descending: bool,
}

impl Sort {
    /// The sort after a click on `column`'s header: that column, flipped
    /// when it already sorts, starting high to low for the numbers people
    /// look for the largest of. A third click goes back to the tree.
    pub(crate) fn clicked(self, column: Column) -> Self {
        if self.column != column {
            return Self {
                column,
                descending: matches!(column, Column::Cpu | Column::Memory),
            };
        }
        let first = matches!(column, Column::Cpu | Column::Memory);
        if self.descending == first {
            Self {
                column,
                descending: !first,
            }
        } else {
            Self::default()
        }
    }
}

/// One row as shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    /// Its index in the listing, which names its selectors.
    pub(crate) index: usize,
    pub(crate) parent: bool,
    pub(crate) collapsed: bool,
}

/// Whether `row` matches `filter`, already lowercase: its name or command
/// holds it, or its pid starts with it.
fn matches(row: &Row, filter: &str) -> bool {
    row.entry.name.to_lowercase().contains(filter)
        || row.entry.command.to_lowercase().contains(filter)
        || row.entry.identity.pid.to_string().starts_with(filter)
}

/// The rows to show, in order. `rows` is depth first, as listed.
pub(crate) fn shown(
    rows: &[Row],
    sort: Sort,
    collapsed: &HashSet<Identity>,
    filter: &str,
) -> Vec<Shown> {
    // Each row's children, from the depth-first listing.
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
    let mut parents: Vec<Option<usize>> = vec![None; rows.len()];
    let mut roots = Vec::new();
    let mut path: Vec<usize> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        while path.len() > row.depth {
            path.pop();
        }
        match path.last() {
            Some(&parent) => {
                children[parent].push(index);
                parents[index] = Some(parent);
            }
            None => roots.push(index),
        }
        path.push(index);
    }
    let filter = filter.trim().to_lowercase();
    let filtering = !filter.is_empty();
    if filtering {
        let mut kept = vec![false; rows.len()];
        for (index, row) in rows.iter().enumerate() {
            if !matches(row, &filter) {
                continue;
            }
            let mut at = Some(index);
            while let Some(index) = at.filter(|&index| !kept[index]) {
                kept[index] = true;
                at = parents[index];
            }
        }
        roots.retain(|&index| kept[index]);
        for list in &mut children {
            list.retain(|&index| kept[index]);
        }
    }
    let order = |list: &mut Vec<usize>| {
        match sort.column {
            Column::Tree => return,
            // Each name is lowered once, not once per comparison.
            Column::Name => list.sort_by_cached_key(|&index| rows[index].entry.name.to_lowercase()),
            Column::Pid => list.sort_by_key(|&index| rows[index].entry.identity.pid),
            Column::Cpu => list.sort_by(|&a, &b| {
                let cpu = |index: usize| rows[index].entry.cpu.unwrap_or(0.);
                cpu(a).total_cmp(&cpu(b))
            }),
            Column::Memory => list.sort_by_key(|&index| rows[index].entry.memory),
        }
        if sort.descending {
            list.reverse();
        }
    };
    order(&mut roots);
    let mut out = Vec::with_capacity(rows.len());
    let mut stack: Vec<usize> = roots.into_iter().rev().collect();
    while let Some(index) = stack.pop() {
        let mut kids = std::mem::take(&mut children[index]);
        let folded = !filtering && collapsed.contains(&rows[index].entry.identity);
        out.push(Shown {
            index,
            parent: !kids.is_empty(),
            collapsed: folded,
        });
        if folded {
            continue;
        }
        order(&mut kids);
        stack.extend(kids.into_iter().rev());
    }
    out
}

#[cfg(test)]
mod tests;
