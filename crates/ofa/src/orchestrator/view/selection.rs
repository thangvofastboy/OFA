//! Which rows the list can select and how the selection moves: the keys of
//! the tab shown, the list line each sits on, and the arrow keys' steps.

use super::{
    Item, OrchestratorView,
    rows::{RunLine, Tab},
};
use gpui::{Context, ScrollStrategy};

impl OrchestratorView {
    /// The selectable keys of the current tab, in order: only the rows of the
    /// page shown, for a tab that pages.
    pub(super) fn keys(&self) -> Vec<String> {
        let items = &self.snapshot.items;
        match self.tab {
            Tab::Issues => self.issue_rows[self.paged_rows(self.issue_rows.len())]
                .iter()
                .map(|row| items[row.item].key.canonical())
                .collect(),
            Tab::PullRequests => self.pull_request_rows
                [self.paged_rows(self.pull_request_rows.len())]
            .iter()
            .map(|row| items[row.item].key.canonical())
            .collect(),
            Tab::Runs => self
                .run_lines
                .iter()
                .filter_map(|line| match line {
                    RunLine::Run(row) => Some(self.snapshot.runs[row.run].id.clone()),
                    RunLine::Group { .. } => None,
                })
                .collect(),
            // Column by column, so the arrow keys walk the board.
            Tab::Board => self
                .board
                .iter()
                .flatten()
                .map(|card| items[card.item].key.canonical())
                .collect(),
            Tab::Skills
            | Tab::Companies
            | Tab::Notes
            | Tab::Lessons
            | Tab::Files
            | Tab::Databases
            | Tab::Kubernetes
            | Tab::ArgoCd
            | Tab::Grafana
            | Tab::Security
            | Tab::Tasks => Vec::new(),
        }
    }

    pub(super) fn selection_listed(&self) -> bool {
        self.selected
            .as_ref()
            .is_some_and(|selected| self.keys().contains(selected))
    }

    /// The item `key` names, or the stand-in of one a run works on that is
    /// no longer listed.
    pub(super) fn item(&self, key: &str) -> Option<&Item> {
        self.snapshot
            .items
            .iter()
            .chain(&self.stand_ins)
            .find(|item| item.key.canonical() == key)
    }

    pub(super) fn move_selection(&mut self, by: isize, cx: &mut Context<Self>) {
        let keys = self.keys();
        if keys.is_empty() {
            return;
        }
        let at = self
            .selected
            .as_ref()
            .and_then(|selected| keys.iter().position(|key| key == selected))
            .unwrap_or(0);
        let next = at.saturating_add_signed(by).min(keys.len() - 1);
        self.selected = Some(keys[next].clone());
        let line = self.line_of(&keys[next]);
        self.scroll.scroll_to_item(line, ScrollStrategy::Center);
        cx.notify();
    }

    /// The list line showing `key`, counting the Runs tab's headings.
    pub(super) fn line_of(&self, key: &str) -> usize {
        let items = &self.snapshot.items;
        match self.tab {
            // A line is a row's place on the page shown, which the list scrolls.
            Tab::Issues => {
                let window = self.paged_rows(self.issue_rows.len());
                self.issue_rows[window]
                    .iter()
                    .position(|row| items[row.item].key.canonical() == key)
            }
            Tab::PullRequests => {
                let window = self.paged_rows(self.pull_request_rows.len());
                self.pull_request_rows[window]
                    .iter()
                    .position(|row| items[row.item].key.canonical() == key)
            }
            Tab::Runs => self.run_lines.iter().position(
                |line| matches!(line, RunLine::Run(row) if self.snapshot.runs[row.run].id == key),
            ),
            // The board scrolls by column, not by line.
            Tab::Board
            | Tab::Skills
            | Tab::Companies
            | Tab::Notes
            | Tab::Lessons
            | Tab::Files
            | Tab::Databases
            | Tab::Kubernetes
            | Tab::ArgoCd
            | Tab::Grafana
            | Tab::Security
            | Tab::Tasks => None,
        }
        .unwrap_or(0)
    }
}
