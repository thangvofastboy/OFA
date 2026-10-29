//! The order the process list shows its rows in: the tree as the OS listed
//! it, or each parent's children sorted by a column, as System Monitor does,
//! with the children of a collapsed parent left out.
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

/// The rows to show, in order. `rows` is depth first, as listed.
pub(crate) fn shown(rows: &[Row], sort: Sort, collapsed: &HashSet<Identity>) -> Vec<Shown> {
    // Each row's children, from the depth-first listing.
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
    let mut roots = Vec::new();
    let mut path: Vec<usize> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        while path.len() > row.depth {
            path.pop();
        }
        match path.last() {
            Some(&parent) => children[parent].push(index),
            None => roots.push(index),
        }
        path.push(index);
    }
    let order = |list: &mut Vec<usize>| {
        if sort.column == Column::Tree {
            return;
        }
        list.sort_by(|&a, &b| {
            let (a, b) = (&rows[a].entry, &rows[b].entry);
            let ordering = match sort.column {
                Column::Tree => std::cmp::Ordering::Equal,
                Column::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                Column::Pid => a.identity.pid.cmp(&b.identity.pid),
                Column::Cpu => a.cpu.unwrap_or(0.).total_cmp(&b.cpu.unwrap_or(0.)),
                Column::Memory => a.memory.cmp(&b.memory),
            };
            if sort.descending {
                ordering.reverse()
            } else {
                ordering
            }
        });
    };
    order(&mut roots);
    let mut out = Vec::with_capacity(rows.len());
    let mut stack: Vec<usize> = roots.into_iter().rev().collect();
    while let Some(index) = stack.pop() {
        let mut kids = std::mem::take(&mut children[index]);
        let folded = collapsed.contains(&rows[index].entry.identity);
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
