//! The Companies page's organization chart, budgets, and permission matrix.
use super::{CompaniesPage, Field, picker::Target};
use crate::{
    company::{self, Action, BudgetField, BudgetPeriod, Company, Edit, PermissionLevel},
    i18n::{tr, trf, trk},
    settings_window::ui,
};
use gpui::{prelude::*, *};

/// How far each level of the chart indents.
const INDENT: f32 = 18.;

impl CompaniesPage {
    pub(super) fn render_org(&self, company: &Company) -> Div {
        let theme = &self.theme;
        let rows = company::rows(company);
        div()
            .debug_selector(|| "companies-org".into())
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Organization chart"), None))
            .when(rows.is_empty(), |chart| {
                chart.child(
                    div()
                        .py(px(8.))
                        .text_size(rems(11. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child(tr("No members yet.")),
                )
            })
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(index, (depth, member))| {
                        let role = company
                            .role(&member.role)
                            .map_or(member.role.as_str(), |role| role.name.as_str())
                            .to_owned();
                        let detail: Vec<&str> = [
                            member
                                .persona
                                .and_then(crate::personas::find)
                                .map(|p| tr(p.name)),
                            member.kind.map(|kind| kind.name()),
                            member.model.as_deref(),
                        ]
                        .into_iter()
                        .flatten()
                        .collect();
                        div()
                            .debug_selector(move || format!("companies-org-{index}"))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .py(px(4.))
                            // Bounded so a deep chart still fits the page.
                            .pl(px(INDENT * depth.min(12) as f32))
                            .child(div().text_color(rgb(theme.subtext())).child(if depth > 0 {
                                "└"
                            } else {
                                "•"
                            }))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(member.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(rems(10. / 16.))
                                    .px(px(5.))
                                    .rounded(px(crate::config::corners::small()))
                                    .border_1()
                                    .border_color(rgb(theme.active))
                                    .text_color(rgb(theme.primary()))
                                    .child(role),
                            )
                            .when(!detail.is_empty(), |row| {
                                row.child(
                                    div()
                                        .text_size(rems(11. / 16.))
                                        .text_color(rgb(theme.subtext()))
                                        .child(detail.join(" \u{b7} ")),
                                )
                            })
                    }),
            )
    }

    pub(super) fn render_budgets(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let budgets = &company.budgets;
        let amount = |value: Option<f64>| value.map(|value| format!("${value:.2}"));
        let spend = company::spend(company, cx);
        let state = company::budget_state(budgets, spend);
        let periods: Vec<(BudgetPeriod, &'static str)> = BudgetPeriod::ALL
            .iter()
            .map(|period| (*period, period.label()))
            .collect();
        let slug = company.slug.clone();
        let view = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Budgets"), None))
            .child(
                ui::row(theme, "companies-budget-period", tr("Period")).control(ui::segmented(
                    theme,
                    "companies-budget-period-control",
                    &periods,
                    Some(budgets.period),
                    true,
                    move |period, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.submit(&slug, Edit::BudgetPeriod(period), cx)
                        });
                    },
                )),
            )
            .child(
                ui::row(theme, "companies-budget-soft", tr("Soft budget"))
                    .description(tr(
                        "Past it, the sidebar's company switcher shows an amber dot.",
                    ))
                    .control(self.text_control(
                        "companies-budget-soft-edit",
                        Field::BudgetAmount(BudgetField::Soft),
                        amount(budgets.soft_usd).as_deref(),
                        true,
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "companies-budget-hard", tr("Hard budget"))
                    .description(tr(
                        "Recorded now; enforced once the approval policy arrives.",
                    ))
                    .control(self.text_control(
                        "companies-budget-hard-edit",
                        Field::BudgetAmount(BudgetField::Hard),
                        amount(budgets.hard_usd).as_deref(),
                        true,
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "companies-budget-run", tr("Per-run limit")).control(
                    self.text_control(
                        "companies-budget-run-edit",
                        Field::BudgetAmount(BudgetField::PerRun),
                        amount(budgets.per_run_hard_usd).as_deref(),
                        true,
                        cx,
                    ),
                ),
            )
            .child(
                ui::row(theme, "companies-budget-spend", tr("Spend this period")).description(
                    match spend {
                        Some(spend) if state.warns() => {
                            trf("${} \u{b7} over the soft budget", &[&format!("{spend:.2}")])
                        }
                        Some(spend) => format!("${spend:.2}"),
                        None => tr("Not tracked per company yet.").to_owned(),
                    },
                ),
            )
    }

    /// Which table the matrix edits: the company's, or one repository's.
    pub(super) fn render_scope(&self, company: &Company, cx: &mut Context<Self>) -> ui::Row {
        let theme = &self.theme;
        let choices = std::iter::once((None, tr("Whole company").to_owned()))
            .chain(company.repos.iter().map(|rule| {
                (
                    Some(rule.path_or_remote.clone()),
                    rule.path_or_remote.clone(),
                )
            }))
            .collect();
        let scope = self.scope.as_deref().filter(|scope| {
            company
                .repos
                .iter()
                .any(|rule| rule.path_or_remote == *scope)
        });
        ui::row(theme, "companies-perm-scope", tr("Applies to"))
            .description(tr(
                "A repository's levels override the company's for that repository.",
            ))
            .control(self.choice_button(
                "companies-perm-scope-control".into(),
                Target::Scope,
                scope.map_or_else(|| tr("Whole company").to_owned(), str::to_owned),
                choices,
                cx,
            ))
    }

    /// One row per action with its level. `editable` false shows the levels
    /// the implicit company uses, which no file holds.
    pub(super) fn render_matrix(
        &self,
        company: &Company,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let repo = self
            .scope
            .as_deref()
            .and_then(|scope| {
                company
                    .repos
                    .iter()
                    .find(|rule| rule.path_or_remote == scope)
            })
            .filter(|_| editable);
        let levels: Vec<(PermissionLevel, &'static str)> = PermissionLevel::ALL
            .iter()
            .map(|level| (*level, level.label()))
            .collect();
        let mut matrix = div()
            .debug_selector(|| "companies-matrix".into())
            .flex()
            .flex_col();
        for action in Action::ALL.iter().copied() {
            let level = company::level(company, repo, action);
            let own = match repo {
                Some(rule) => rule.permissions.get(action),
                None => company.permissions.get(action),
            };
            let inherited = match (repo, own) {
                (_, Some(_)) => None,
                (Some(_), None) => Some(tr("From the company")),
                (None, None) => Some(tr("Default")),
            };
            let view = cx.entity().downgrade();
            let slug = company.slug.clone();
            let scope = repo.map(|rule| rule.path_or_remote.clone());
            let set = move |level: Option<PermissionLevel>, cx: &mut App| {
                let edit = Edit::Permission {
                    repo: scope.clone(),
                    action,
                    level,
                };
                let _ = view.update(cx, |this, cx| this.submit(&slug, edit, cx));
            };
            let reset = set.clone();
            let mut row = ui::row(theme, action.selector(), tr(action.label()))
                .description(match inherited {
                    Some(source) => format!("{} \u{b7} {source}", action.key()),
                    None => action.key().to_owned(),
                })
                .control(ui::segmented(
                    theme,
                    action.selector(),
                    &levels,
                    Some(level),
                    editable,
                    move |level, _, cx| set(Some(level), cx),
                ));
            if editable && own.is_some() {
                row = row.control(
                    ui::button(
                        theme,
                        format!("{}-reset", action.selector()),
                        tr("Reset"),
                        true,
                    )
                    .on_click(move |_, _, cx| reset(None, cx)),
                );
            }
            matrix = matrix.child(row);
        }
        matrix
    }
}
