//! Paging of the Issues and Pull requests lists. A list longer than a page
//! shows one page at a time, with Previous and Next under it. The page is
//! kept while the tab, filters, sort and search stay the same, and goes back to
//! the first page when any of them change. Keys, line positions and drawn rows
//! all use the same window, so the arrow keys never land on a row off the page.

use super::{
    OrchestratorView,
    rows::{Filters, Sort, Tab},
};
use crate::i18n::trf;
use gpui::{prelude::*, *};
use std::ops::Range;

/// Rows per page for the Issues and Pull requests tabs.
pub(crate) const PAGE_SIZE: usize = 100;

/// What a page is of: a change to any of these starts again at page 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Basis {
    pub(crate) tab: Tab,
    pub(crate) filters: Filters,
    pub(crate) sort: Sort,
    pub(crate) query: String,
}

/// How many pages `total` rows make; an empty list is one (empty) page.
pub(crate) fn page_count(total: usize) -> usize {
    total.div_ceil(PAGE_SIZE).max(1)
}

/// The rows of page `page` out of `total`.
pub(crate) fn window(total: usize, page: usize) -> Range<usize> {
    let start = (page * PAGE_SIZE).min(total);
    start..(start + PAGE_SIZE).min(total)
}

impl OrchestratorView {
    /// The rows the current page shows, for a tab that pages, else all of them.
    pub(super) fn paged_rows(&self, total: usize) -> Range<usize> {
        match self.tab {
            Tab::Issues | Tab::PullRequests => window(total, self.page),
            _ => 0..total,
        }
    }

    /// Settles the page of the tab's own list after the rows were rebuilt.
    pub(super) fn settle_page_for_tab(&mut self) {
        let total = match self.tab {
            Tab::Issues => self.issue_rows.len(),
            Tab::PullRequests => self.pull_request_rows.len(),
            _ => 0,
        };
        self.settle_page(total);
    }

    /// Returns to the first page when the view's basis changed, and keeps the
    /// page within the list after a shorter sync.
    pub(super) fn settle_page(&mut self, total: usize) {
        let basis = Basis {
            tab: self.tab,
            filters: self.filters,
            sort: self.sort,
            query: self.query.clone(),
        };
        if self.page_basis.as_ref() != Some(&basis) {
            self.page_basis = Some(basis);
            self.page = 0;
        }
        self.page = self.page.min(page_count(total) - 1);
    }

    /// The Previous and Next row under a paging list, or nothing when the list
    /// fits one page.
    pub(super) fn render_pager(&self, total: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        if total <= PAGE_SIZE {
            return None;
        }
        let theme = &self.look.theme;
        let pages = page_count(total);
        let button = |id: &'static str, label: &'static str, enabled: bool| {
            div()
                .id(id)
                .px_2()
                .py(px(2.))
                .rounded(px(crate::config::corners::small()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.surface))
                .text_color(rgb(if enabled {
                    theme.foreground
                } else {
                    theme.muted
                }))
                .when(enabled, |b| {
                    b.cursor_pointer().hover(|s| s.bg(rgb(theme.active)))
                })
                .child(label)
        };
        let previous = self.page > 0;
        let next = self.page + 1 < pages;
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .pt_1()
                .child(
                    button(
                        "orchestrator-page-previous",
                        crate::i18n::tr("Previous"),
                        previous,
                    )
                    .when(previous, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| {
                            this.page = this.page.saturating_sub(1);
                            cx.notify();
                        }))
                    }),
                )
                .child(
                    div()
                        .text_size(self.look.small())
                        .text_color(rgb(theme.muted))
                        .child(trf("Page {} of {}", &[&(self.page + 1), &pages])),
                )
                .child(
                    button("orchestrator-page-next", crate::i18n::tr("Next"), next).when(
                        next,
                        |b| {
                            b.on_click(cx.listener(|this, _, _, cx| {
                                this.page += 1;
                                cx.notify();
                            }))
                        },
                    ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
