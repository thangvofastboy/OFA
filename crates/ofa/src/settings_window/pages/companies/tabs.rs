//! The page's tabs, so a company is set up a part at a time instead of on
//! one long page: the overview, the workflow board, the basics and the team are what every
//! company needs, and show by default; automation and rules wait behind "Show advanced
//! settings", so a new company is not a wall of budgets, gates, routines and
//! permission levels before it has a member.
use super::{CompaniesPage, ui};
use crate::{
    company::Company,
    i18n::{tr, trk},
};
use gpui::{prelude::*, *};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::settings_window) enum Tab {
    /// Where the company stands: autopilot, spend, today, team, repositories.
    #[default]
    Overview,
    /// Every run on a board, by stage, with its progress and timeline.
    Workflow,
    /// Name, goal, GitHub account and repositories.
    Basics,
    /// Roles, members and the organization chart.
    Team,
    /// Autopilot, routines and handoffs.
    Automation,
    /// Budgets, quality gates and permission levels.
    Rules,
}

impl Tab {
    /// In the order the tab bar shows them.
    const ALL: &[Self] = &[
        Self::Overview,
        Self::Workflow,
        Self::Basics,
        Self::Team,
        Self::Automation,
        Self::Rules,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Overview => trk("Overview"),
            Self::Workflow => trk("Workflow"),
            Self::Basics => trk("Basics"),
            Self::Team => trk("Team"),
            Self::Automation => trk("Automation"),
            Self::Rules => trk("Rules"),
        }
    }

    /// Shown only with the advanced settings on.
    fn advanced(self) -> bool {
        matches!(self, Self::Automation | Self::Rules)
    }
}

impl CompaniesPage {
    /// The tab the page shows: the chosen one, or Overview while the chosen
    /// one is hidden with the advanced settings.
    pub(super) fn shown_tab(&self) -> Tab {
        match self.tab.advanced() && !self.advanced {
            true => Tab::Overview,
            false => self.tab,
        }
    }

    /// Shows `tab`, turning the advanced settings on when it needs them,
    /// as a test reaches a tab without clicking the switch first.
    #[cfg(test)]
    pub(in crate::settings_window) fn open_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.advanced |= tab.advanced();
        self.show_tab(tab, cx);
    }

    pub(super) fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.editing = None;
        self.pick = None;
        cx.notify();
    }

    /// The tab bar, and the switch that shows the advanced tabs.
    pub(super) fn render_tabs(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let options: Vec<(Tab, &'static str)> = Tab::ALL
            .iter()
            .filter(|tab| self.advanced || !tab.advanced())
            .map(|tab| (*tab, tr(tab.label())))
            .collect();
        let view = cx.entity().downgrade();
        let advanced = self.advanced;
        div()
            .debug_selector(|| "companies-tabs".into())
            .mt(px(16.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .child(ui::segmented(
                theme,
                "companies-tab",
                &options,
                Some(self.shown_tab()),
                true,
                move |tab, _, cx| {
                    let _ = view.update(cx, |this, cx| this.show_tab(tab, cx));
                },
            ))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(rems(12. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(tr("Show advanced settings"))
                    .child(
                        ui::toggle(theme, "companies-advanced-toggle", advanced, true).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.advanced = !advanced;
                                if !this.advanced && this.tab.advanced() {
                                    this.tab = Tab::Overview;
                                }
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .when(!advanced, |bar| {
                bar.child(
                    div()
                        .w_full()
                        .text_size(rems(11. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child(tr(
                            "Autopilot, routines, handoffs, budgets, quality gates and permission levels are under the advanced settings.",
                        )),
                )
            })
    }

    /// The shown tab's sections.
    pub(super) fn render_tab(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let page = div().flex().flex_col();
        match self.shown_tab() {
            Tab::Overview => page.child(self.render_overview(company, cx)),
            Tab::Workflow => page.child(self.render_workflow(company, cx)),
            Tab::Basics => page
                .child(self.render_general(company, cx))
                .child(self.render_repos(company, cx)),
            Tab::Team => page
                .child(self.render_roles(company, cx))
                .child(self.render_members(company, cx))
                .child(self.render_org(company)),
            Tab::Automation => page
                .child(self.render_autopilot(company, cx))
                .child(self.render_assistant(company, cx))
                .child(self.render_routines(company, cx))
                .child(self.render_handoffs(company, cx)),
            Tab::Rules => page
                .child(self.render_review_gate(company, cx))
                .child(self.render_budgets(company, cx))
                .child(self.render_gates(company, cx))
                .child(ui::section(theme, trk("Permissions"), None))
                .child(self.render_scope(company, cx))
                .child(self.render_matrix(company, true, cx)),
        }
    }
}
