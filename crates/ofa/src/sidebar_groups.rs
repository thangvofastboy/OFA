//! Groups the user makes in the sidebar's spaces and agents lists. A group is
//! a name, a fold, and the members it holds, shown under a header. They are
//! this client's view only, kept in its preferences: the daemon never hears
//! of them, and a member it no longer lists is simply not shown.
//!
//! [`arrange`] turns a list into the rows the sidebar paints, with each
//! group's members together under its header. It is pure, so the painted
//! order, the shortcuts, and the numbered rows all come from one function.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Groups kept per list, and members per group: far more than anyone makes.
pub(crate) const MAX_GROUPS: usize = 32;
pub(crate) const MAX_MEMBERS: usize = 256;
/// Characters in a group's name, as its header shows it.
pub(crate) const MAX_NAME_CHARS: usize = 48;

/// Which sidebar list a group belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Spaces,
    Agents,
}

/// A workspace or agent pane, by the endpoint that owns it and its ID.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Member {
    pub endpoint: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Group {
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default)]
    pub members: Vec<Member>,
}

/// Every group the user made, per list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Groups {
    #[serde(default)]
    pub spaces: Vec<Group>,
    #[serde(default)]
    pub agents: Vec<Group>,
}

/// A name as the user typed it, with its spacing collapsed and control
/// characters dropped; `None` when nothing is left to show.
pub(crate) fn clean_name(name: &str) -> Option<String> {
    let visible: String = name.chars().filter(|c| !c.is_control()).collect();
    let joined = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    (!joined.is_empty()).then(|| joined.chars().take(MAX_NAME_CHARS).collect())
}

impl Groups {
    pub(crate) fn of(&self, kind: Kind) -> &[Group] {
        match kind {
            Kind::Spaces => &self.spaces,
            Kind::Agents => &self.agents,
        }
    }

    fn of_mut(&mut self, kind: Kind) -> &mut Vec<Group> {
        match kind {
            Kind::Spaces => &mut self.spaces,
            Kind::Agents => &mut self.agents,
        }
    }

    /// The group `member` belongs to. A member is in one group; should stored
    /// data name it twice, the first group wins.
    pub(crate) fn group_of(&self, kind: Kind, member: &Member) -> Option<usize> {
        self.of(kind)
            .iter()
            .position(|group| group.members.contains(member))
    }

    /// Puts `member` in the group called `name`, creating that group when no
    /// group has the name (compared without case). Returns the group's index,
    /// or `None` when the name is empty or a limit is reached.
    pub(crate) fn assign(&mut self, kind: Kind, member: Member, name: &str) -> Option<usize> {
        let name = clean_name(name)?;
        self.unassign(kind, &member);
        let groups = self.of_mut(kind);
        let index = match groups
            .iter()
            .position(|group| group.name.to_lowercase() == name.to_lowercase())
        {
            Some(index) => index,
            None if groups.len() < MAX_GROUPS => {
                groups.push(Group {
                    name,
                    collapsed: false,
                    members: Vec::new(),
                });
                groups.len() - 1
            }
            None => return None,
        };
        let group = &mut groups[index];
        if group.members.len() >= MAX_MEMBERS {
            return None;
        }
        group.members.push(member);
        Some(index)
    }

    /// Takes `member` out of whichever group holds it.
    pub(crate) fn unassign(&mut self, kind: Kind, member: &Member) {
        for group in self.of_mut(kind) {
            group.members.retain(|held| held != member);
        }
    }

    /// Deletes the group `member` is in. Its other members stay in the list,
    /// ungrouped.
    pub(crate) fn delete_group_of(&mut self, kind: Kind, member: &Member) -> bool {
        match self.group_of(kind, member) {
            Some(index) => {
                self.of_mut(kind).remove(index);
                true
            }
            None => false,
        }
    }

    pub(crate) fn toggle(&mut self, kind: Kind, index: usize) {
        if let Some(group) = self.of_mut(kind).get_mut(index) {
            group.collapsed = !group.collapsed;
        }
    }
}

/// One row of a sidebar list: a group's header, or an item of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Slot<T> {
    /// A group's header. `count` is the members it holds in the list.
    Header {
        group: usize,
        count: usize,
        collapsed: bool,
    },
    Item(T),
}

/// How [`arrange`] lays a list out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrangement {
    /// The list's own order with collapsed members left out, and no headers.
    /// A drag keeps this order so its drop targets match what is painted.
    Listed,
    /// Each group's members together under its header, groups first in the
    /// order they were made, and the ungrouped items after them.
    Grouped,
}

/// Lays out `items` for a sidebar list. `member_of` names an item's member,
/// if it has one; an item without one is never grouped.
pub(crate) fn arrange<T>(
    items: Vec<T>,
    member_of: impl Fn(&T) -> Option<Member>,
    groups: &[Group],
    arrangement: Arrangement,
) -> Vec<Slot<T>> {
    let mut index = HashMap::new();
    for (position, group) in groups.iter().enumerate() {
        for member in &group.members {
            index.entry(member.clone()).or_insert(position);
        }
    }
    let collapsed = |group: usize| groups.get(group).is_some_and(|group| group.collapsed);
    let group_of = |item: &T| member_of(item).and_then(|member| index.get(&member).copied());
    match arrangement {
        Arrangement::Listed => items
            .into_iter()
            .filter(|item| !group_of(item).is_some_and(collapsed))
            .map(Slot::Item)
            .collect(),
        Arrangement::Grouped => {
            let mut buckets: Vec<Vec<T>> = groups.iter().map(|_| Vec::new()).collect();
            let mut ungrouped = Vec::new();
            for item in items {
                match group_of(&item) {
                    Some(group) => buckets[group].push(item),
                    None => ungrouped.push(item),
                }
            }
            let mut slots = Vec::new();
            for (group, bucket) in buckets.into_iter().enumerate() {
                let folded = collapsed(group);
                slots.push(Slot::Header {
                    group,
                    count: bucket.len(),
                    collapsed: folded,
                });
                if !folded {
                    slots.extend(bucket.into_iter().map(Slot::Item));
                }
            }
            slots.extend(ungrouped.into_iter().map(Slot::Item));
            slots
        }
    }
}

/// Maps each item of a laid-out list and keeps the headers as they are.
pub(crate) fn map_items<T, U>(slots: Vec<Slot<T>>, mut map: impl FnMut(T) -> U) -> Vec<Slot<U>> {
    slots
        .into_iter()
        .map(|slot| match slot {
            Slot::Header {
                group,
                count,
                collapsed,
            } => Slot::Header {
                group,
                count,
                collapsed,
            },
            Slot::Item(item) => Slot::Item(map(item)),
        })
        .collect()
}

/// Unwraps the rows of each item of a laid-out list whose items are several
/// rows, such as a workspace with the checkouts folded under it.
pub(crate) fn flatten<T>(slots: Vec<Slot<Vec<T>>>) -> Vec<Slot<T>> {
    slots
        .into_iter()
        .flat_map(|slot| match slot {
            Slot::Header {
                group,
                count,
                collapsed,
            } => vec![Slot::Header {
                group,
                count,
                collapsed,
            }],
            Slot::Item(rows) => rows.into_iter().map(Slot::Item).collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests;
