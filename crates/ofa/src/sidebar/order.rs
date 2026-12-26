//! The order the sidebar lists workspaces and agents in, which the previous,
//! next, and numbered shortcuts step through, as Herdr's TUI steps through
//! its own sidebar: every listed host's rows, top to bottom.

use super::agents::{agent_place, panel_agents};
use crate::sidebar_groups::{Arrangement, Slot};
use crate::{HerdrWindow, controls::Command, state::LiveState};
use herdr_client::protocol::{ClientShellAgent, ClientShellSnapshot};

/// A listed row: its host, by endpoint index, and the workspace or agent
/// pane it shows.
pub(crate) type Row<'a> = (usize, &'a str);

/// A listed agent for the agents grid: its host, by endpoint index, the
/// agent, and its workspace and, when it earns a place, tab labels.
pub(crate) type GridAgent<'a> = (
    usize,
    &'a ClientShellAgent,
    Option<(&'a str, Option<&'a str>)>,
);

impl HerdrWindow {
    /// Each host the sidebar lists, with the live state it draws from.
    fn listed_lives(&self) -> impl Iterator<Item = (usize, &LiveState)> {
        self.displayed_devices()
            .into_iter()
            .filter(|(_, endpoint)| endpoint.enabled && self.device_visible(&endpoint.id))
            .map(|(index, endpoint)| {
                let live = if index == self.selected_endpoint {
                    &self.live
                } else {
                    &endpoint.live
                };
                (index, live)
            })
    }

    /// Each host the sidebar lists, with the snapshot it draws from.
    fn listed_hosts(&self) -> impl Iterator<Item = (usize, &ClientShellSnapshot)> {
        self.listed_lives()
            .filter_map(|(index, live)| live.snapshot.as_deref().map(|snapshot| (index, snapshot)))
    }

    /// The workspace rows the sidebar shows: a folded group or host hides
    /// its rows here too, and a user group's rows come together in the order
    /// it paints them.
    pub(crate) fn sidebar_workspaces(&self) -> Vec<Row<'_>> {
        let multi = self.endpoints.len() > 1;
        self.listed_hosts()
            .filter(|(index, _)| !(multi && self.endpoints[*index].collapsed))
            .flat_map(|(index, snapshot)| {
                let collapsed = if index == 0 {
                    &self.collapsed_repos
                } else {
                    &self.endpoints[index].collapsed_repos
                };
                self.space_slots(index, snapshot, collapsed, Arrangement::Grouped)
                    .into_iter()
                    .filter_map(move |slot| match slot {
                        Slot::Item((row, _, _)) => {
                            Some((index, snapshot.workspaces[row].workspace_id.as_str()))
                        }
                        Slot::Header { .. } => None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Every listed host's agents in the panel's sort, before the groups.
    pub(super) fn listed_agents(&self) -> Vec<(usize, &ClientShellAgent)> {
        panel_agents(self.listed_lives(), self.agent_sort)
    }

    /// Every agent the sidebar lists, in the panel's sort, whether or not a
    /// folded group hides its row, with its host, by endpoint index, and
    /// its workspace and tab labels: the agents grid's tiles.
    pub(crate) fn grid_agents(&self) -> Vec<GridAgent<'_>> {
        self.listed_agents()
            .into_iter()
            .map(|(index, agent)| {
                let live = if index == self.selected_endpoint {
                    Some(&self.live)
                } else {
                    self.endpoints.get(index).map(|endpoint| &endpoint.live)
                };
                let place = live
                    .and_then(|live| live.snapshot.as_deref())
                    .and_then(|snapshot| agent_place(agent, snapshot));
                (index, agent, place)
            })
            .collect()
    }

    /// The agents the panel lists, in the order it paints them and without
    /// the headers. Painting and stepping both read it, so a shortcut lands
    /// on the row below.
    pub(super) fn panel_agents(&self) -> Vec<(usize, &ClientShellAgent)> {
        self.agent_slots(Arrangement::Grouped)
            .into_iter()
            .filter_map(|slot| match slot {
                Slot::Item(agent) => Some(agent),
                Slot::Header { .. } => None,
            })
            .collect()
    }

    /// The agent panel's rows, whether or not the panel is shown, as Herdr
    /// steps through its agents either way.
    pub(crate) fn sidebar_agents(&self) -> Vec<Row<'_>> {
        self.panel_agents()
            .into_iter()
            .map(|(index, agent)| (index, agent.pane_id.as_str()))
            .collect()
    }
}

/// Which row a sidebar step lands on. `current` is the focused row, if the
/// sidebar lists it; `selected` is the selected host. Previous and next wrap
/// around, and start from an end when nothing listed is focused. A numbered
/// workspace counts only the selected host's rows and a numbered agent every
/// host's, as Herdr numbers them.
pub(crate) fn step(
    rows: &[Row<'_>],
    current: Option<usize>,
    selected: usize,
    command: Command,
) -> Option<usize> {
    let len = rows.len();
    if len == 0 {
        return None;
    }
    match command {
        Command::PreviousWorkspace | Command::PreviousAgent => {
            Some(current.map_or(len - 1, |index| (index + len - 1) % len))
        }
        Command::NextWorkspace | Command::NextAgent => {
            Some(current.map_or(0, |index| (index + 1) % len))
        }
        Command::WorkspaceNumber(number) => rows
            .iter()
            .enumerate()
            .filter(|(_, (host, _))| *host == selected)
            .nth(usize::from(number).checked_sub(1)?)
            .map(|(index, _)| index),
        Command::AgentNumber(number) => {
            let index = usize::from(number).checked_sub(1)?;
            (index < len).then_some(index)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_wrap_and_start_from_an_end() {
        let rows = [(0, "a"), (0, "b"), (1, "c")];
        for (command, current, expected) in [
            (Command::NextWorkspace, Some(0), Some(1)),
            (Command::NextWorkspace, Some(2), Some(0)),
            (Command::NextWorkspace, None, Some(0)),
            (Command::PreviousWorkspace, Some(0), Some(2)),
            (Command::PreviousWorkspace, Some(2), Some(1)),
            (Command::PreviousWorkspace, None, Some(2)),
            (Command::NextAgent, Some(1), Some(2)),
            (Command::PreviousAgent, None, Some(2)),
        ] {
            assert_eq!(step(&rows, current, 0, command), expected, "{command:?}");
        }
        for command in [Command::NextWorkspace, Command::PreviousAgent] {
            assert_eq!(step(&[], None, 0, command), None);
        }
        assert_eq!(step(&rows, Some(0), 0, Command::Tab), None);
    }

    #[test]
    fn numbers_count_from_one() {
        let rows = [(0, "a"), (1, "b"), (0, "c"), (1, "d")];
        // A numbered workspace counts the selected host's rows only.
        assert_eq!(step(&rows, None, 0, Command::WorkspaceNumber(2)), Some(2));
        assert_eq!(step(&rows, None, 1, Command::WorkspaceNumber(1)), Some(1));
        assert_eq!(step(&rows, None, 1, Command::WorkspaceNumber(3)), None);
        assert_eq!(step(&rows, None, 0, Command::WorkspaceNumber(0)), None);
        // A numbered agent counts every host's.
        assert_eq!(step(&rows, None, 0, Command::AgentNumber(4)), Some(3));
        assert_eq!(step(&rows, None, 0, Command::AgentNumber(5)), None);
        assert_eq!(step(&rows, None, 0, Command::AgentNumber(0)), None);
    }
}
