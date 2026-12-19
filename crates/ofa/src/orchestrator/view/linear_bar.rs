//! Linear controls & Projects list for the Orchestrator's Linear mode:
//! multi-team picker, Issues vs Projects toggle, Assignee & Project filters.

use super::{
    OrchestratorView,
    look::{BLUE, GREEN},
    rows::{LinearViewMode, ProjectSummary},
};
use crate::{
    config::corners,
    i18n::{tr, trf},
    orchestrator::Provider,
};
use gpui::{prelude::*, *};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Menu {
    Teams,
    Assignee,
    Project,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) view_mode: LinearViewMode,
    pub(super) selected_teams: HashSet<String>,
    pub(super) assignee: Option<String>,
    pub(super) project: Option<String>,
    pub(super) menu: Option<Menu>,
    pub(super) project_rows: Vec<ProjectSummary>,
}

impl State {
    pub(super) fn seed_from_config(&mut self) {
        if self.selected_teams.is_empty() {
            for team in crate::orchestrator::linear::filter::current().teams {
                self.selected_teams.insert(team);
            }
        }
    }
}

impl OrchestratorView {
    pub(super) fn is_linear_mode(&self) -> bool {
        self.filters.provider == Some(Provider::Linear)
    }

    pub(super) fn render_linear_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.is_linear_mode() || self.tab != super::rows::Tab::Issues {
            return None;
        }
        let look = &self.look;
        let theme = &look.theme;
        let ui = &self.linear_ui;
        let team_label = match ui.selected_teams.len() {
            0 => tr("All teams").to_owned(),
            1 => ui.selected_teams.iter().next().cloned().unwrap_or_default(),
            n => trf("{} teams", &[&n]),
        };
        let assignee_label = match ui.assignee.as_deref() {
            None => tr("Assignee").to_owned(),
            Some("__unassigned__") => tr("Unassigned").to_owned(),
            Some(name) => name.to_owned(),
        };
        let project_label = match ui.project.as_deref() {
            None => tr("Project").to_owned(),
            Some("__none__") => tr("No project").to_owned(),
            Some(name) => name.to_owned(),
        };

        let mode_pill = |id: &'static str, mode: LinearViewMode, label: &'static str| {
            let active = ui.view_mode == mode;
            div()
                .id(id)
                .px_2()
                .py(px(2.))
                .rounded(px(corners::control()))
                .cursor_pointer()
                .bg(rgb(if active {
                    theme.primary_wash()
                } else {
                    theme.surface
                }))
                .border_1()
                .border_color(rgb(if active {
                    theme.primary()
                } else {
                    theme.active
                }))
                .text_size(look.small())
                .text_color(rgb(if active {
                    theme.foreground
                } else {
                    theme.subtext()
                }))
                .child(tr(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.linear_ui.view_mode = mode;
                    this.linear_ui.menu = None;
                    cx.notify();
                }))
        };

        let picker = |id: &'static str, menu: Menu, label: String, active: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py(px(2.))
                .rounded(px(corners::control()))
                .cursor_pointer()
                .bg(rgb(if active {
                    theme.primary_wash()
                } else {
                    theme.surface
                }))
                .border_1()
                .border_color(rgb(if active {
                    theme.primary()
                } else {
                    theme.active
                }))
                .text_size(look.small())
                .text_color(rgb(if active {
                    theme.foreground
                } else {
                    theme.subtext()
                }))
                .child(label)
                .child(look.icon("icons/chevron-down.svg", 10., theme.muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.linear_ui.menu = if this.linear_ui.menu == Some(menu) {
                        None
                    } else {
                        Some(menu)
                    };
                    cx.notify();
                }))
        };

        let any_filter =
            !ui.selected_teams.is_empty() || ui.assignee.is_some() || ui.project.is_some();

        Some(
            div()
                .flex_none()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .px_4()
                .pb_2()
                .child(mode_pill(
                    "linear-mode-issues",
                    LinearViewMode::Issues,
                    "Issues",
                ))
                .child(mode_pill(
                    "linear-mode-projects",
                    LinearViewMode::Projects,
                    "Projects",
                ))
                .child(div().w(px(1.)).h(px(14.)).bg(rgb(theme.active)))
                .child(picker(
                    "linear-picker-teams",
                    Menu::Teams,
                    team_label,
                    !ui.selected_teams.is_empty(),
                ))
                .child(picker(
                    "linear-picker-assignee",
                    Menu::Assignee,
                    assignee_label,
                    ui.assignee.is_some(),
                ))
                .when(ui.view_mode == LinearViewMode::Issues, |row| {
                    row.child(picker(
                        "linear-picker-project",
                        Menu::Project,
                        project_label,
                        ui.project.is_some(),
                    ))
                })
                .when(any_filter, |row| {
                    row.child(
                        look.button("linear-clear-filters", tr("Reset"), false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.linear_ui.selected_teams.clear();
                                this.linear_ui.assignee = None;
                                this.linear_ui.project = None;
                                this.linear_ui.menu = None;
                                this.save_linear_teams(&[]);
                                this.refresh_rows();
                                this.refresh();
                                cx.notify();
                            })),
                    )
                }),
        )
    }

    pub(super) fn render_linear_projects(&self, cx: &mut Context<Self>) -> AnyElement {
        let projects = &self.linear_ui.project_rows;
        if projects.is_empty() {
            return self.render_empty(cx).into_any_element();
        }
        let list = uniform_list(
            "linear-project-rows",
            projects.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let look = &this.look;
                let theme = &look.theme;
                range
                    .map(|idx| {
                        let proj = &this.linear_ui.project_rows[idx];
                        let name = proj.name.clone();
                        let meta = proj.teams.join(" · ");
                        let hover = theme.surface;
                        div()
                            .id(("linear-project-row", idx))
                            .debug_selector(move || format!("linear-project-row-{idx}"))
                            .w_full()
                            .h(px(look.row(36.)))
                            .px_4()
                            .flex()
                            .items_center()
                            .gap_3()
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(hover)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.linear_ui.project = Some(name.clone());
                                this.linear_ui.view_mode = LinearViewMode::Issues;
                                this.linear_ui.menu = None;
                                if this.query.is_empty() {
                                    this.refresh_rows();
                                    cx.notify();
                                } else {
                                    // Project search matches names; issue search matches issue text.
                                    this.search.update(cx, |search, cx| search.clear(cx));
                                }
                            }))
                            .child(look.dot(look.hue(BLUE), 7.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(proj.name.clone()),
                            )
                            .when(!meta.is_empty(), |row| row.child(look.chip(meta)))
                            .child(look.badge(trf("{} active", &[&proj.in_progress]), BLUE))
                            .child(look.badge(trf("{} issues", &[&proj.total]), GREEN))
                            .into_any_element()
                    })
                    .collect()
            }),
        )
        .flex_1()
        .min_h_0();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(list)
            .into_any_element()
    }

    pub(super) fn render_linear_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.linear_ui.menu?;
        let theme = &self.look.theme;
        let rows: Vec<AnyElement> = match menu {
            Menu::Teams => {
                let mut keys: Vec<String> = self
                    .snapshot
                    .linear_teams
                    .iter()
                    .map(|t| t.key.clone())
                    .collect();
                for item in self.snapshot.items.iter() {
                    if item.key.source.provider == Provider::Linear {
                        let key = item
                            .linear
                            .as_ref()
                            .and_then(|m| m.team_key.as_ref())
                            .unwrap_or(&item.key.source.repository);
                        if !keys.contains(key) {
                            keys.push(key.clone());
                        }
                    }
                }
                keys.sort();
                keys.into_iter()
                    .enumerate()
                    .map(|(i, key)| {
                        let picked = self.linear_ui.selected_teams.contains(&key);
                        let label = self
                            .snapshot
                            .linear_teams
                            .iter()
                            .find(|t| t.key == key)
                            .map(|t| format!("{} · {}", t.key, t.name))
                            .unwrap_or_else(|| key.clone());
                        let click_key = key.clone();
                        div()
                            .id(("linear-team-opt", i))
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_1()
                            .rounded(px(corners::control()))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(theme.hover())))
                            .when(picked, |el| el.bg(rgb(theme.active)))
                            .child(if picked { "✓" } else { " " })
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.linear_ui.selected_teams.remove(&click_key) {
                                    this.linear_ui.selected_teams.insert(click_key.clone());
                                }
                                let mut next: Vec<String> =
                                    this.linear_ui.selected_teams.iter().cloned().collect();
                                next.sort();
                                this.save_linear_teams(&next);
                                this.refresh_rows();
                                this.refresh();
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .collect()
            }
            Menu::Assignee => {
                let mut assignees: Vec<String> = self
                    .snapshot
                    .items
                    .iter()
                    .filter(|item| item.key.source.provider == Provider::Linear)
                    .filter_map(|item| item.linear.as_ref().and_then(|m| m.assignee.clone()))
                    .collect();
                assignees.sort();
                assignees.dedup();
                let mut opts: Vec<(Option<String>, String)> = vec![
                    (None, tr("All assignees").to_owned()),
                    (
                        Some("__unassigned__".to_owned()),
                        tr("Unassigned").to_owned(),
                    ),
                ];
                opts.extend(assignees.into_iter().map(|a| (Some(a.clone()), a)));
                opts.into_iter()
                    .enumerate()
                    .map(|(i, (val, label))| {
                        let picked = self.linear_ui.assignee == val;
                        div()
                            .id(("linear-assignee-opt", i))
                            .px_3()
                            .py_1()
                            .rounded(px(corners::control()))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(theme.hover())))
                            .when(picked, |el| el.bg(rgb(theme.active)))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.linear_ui.assignee = val.clone();
                                this.linear_ui.menu = None;
                                this.refresh_rows();
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .collect()
            }
            Menu::Project => {
                let mut projects: Vec<String> = self
                    .snapshot
                    .items
                    .iter()
                    .filter(|item| item.key.source.provider == Provider::Linear)
                    .filter_map(|item| item.linear.as_ref().and_then(|m| m.project.clone()))
                    .collect();
                projects.sort();
                projects.dedup();
                let mut opts: Vec<(Option<String>, String)> = vec![
                    (None, tr("All projects").to_owned()),
                    (Some("__none__".to_owned()), tr("No project").to_owned()),
                ];
                opts.extend(projects.into_iter().map(|p| (Some(p.clone()), p)));
                opts.into_iter()
                    .enumerate()
                    .map(|(i, (val, label))| {
                        let picked = self.linear_ui.project == val;
                        div()
                            .id(("linear-project-opt", i))
                            .px_3()
                            .py_1()
                            .rounded(px(corners::control()))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(theme.hover())))
                            .when(picked, |el| el.bg(rgb(theme.active)))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.linear_ui.project = val.clone();
                                this.linear_ui.menu = None;
                                this.refresh_rows();
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .collect()
            }
        };
        Some(
            deferred(
                crate::popup_style::popup(div(), theme)
                    .id("linear-filter-menu")
                    .absolute()
                    .top(px(116.))
                    .left(px(16.))
                    .min_w(px(210.))
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .p_1()
                    .flex()
                    .flex_col()
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.linear_ui.menu = None;
                        cx.notify();
                    }))
                    .children(rows),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn save_linear_teams(&self, teams: &[String]) {
        let mut current = crate::orchestrator::linear::filter::current();
        current.teams = teams.to_vec();
        crate::orchestrator::linear::filter::set(&current);
        let owned = teams.to_vec();
        std::thread::Builder::new()
            .name("save-linear-teams".into())
            .spawn(move || {
                let _ = crate::config::Config::save_preference(
                    crate::config::preferences::Preference::LinearTeams(owned),
                );
            })
            .ok();
    }
}
