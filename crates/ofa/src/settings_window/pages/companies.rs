//! Settings › Companies: the companies, picked one at a time, and the
//! picked one's settings in tabs: Basics and Team always, Automation and
//! Rules behind "Show advanced settings". New companies are made in a
//! two-step panel (`create`). Every change is
//! a typed [`Edit`] written off the UI thread by `company::edit_file`, which
//! keeps the file's comments and refuses a change that would not load;
//! "Open TOML" is the fallback for everything else.
mod activity_chart;
mod autopilot;
mod create;
mod gates;
mod handoffs;
mod helpers;
mod matrix;
mod overview;
mod people;
mod picker;
mod reports;
mod routines;
mod switcher;
mod tabs;
mod workflow;

#[cfg(test)]
pub(in crate::settings_window) use handoffs::new_handoff;
pub(in crate::settings_window) use tabs::Tab;

use super::super::ui;
use crate::{
    company::{self, Companies, Company, Edit},
    config::{FontConfig, Theme},
    i18n::{tr, trk},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use picker::Pick;
use std::{path::PathBuf, sync::Arc};

/// A text the page is asking for, and what saving it does.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::settings_window) enum Field {
    /// The `[assistant]` model.
    AssistantModel,
    /// An `[autopilot]` setting written as text.
    Autopilot(company::AutopilotField),
    BudgetAmount(company::BudgetField),
    /// A gate setting of the company, or of a repository's rule.
    Gate(Option<String>, company::GateField),
    /// A description an assistant drafts a company from.
    GenerateCompany,
    GithubAccount,
    Goal,
    MemberHost(String),
    MemberModel(String),
    MemberName(String),
    MemberProfile(String),
    MemberSkills(String),
    Name,
    NewCompany,
    NewMember,
    NewRepo,
    NewRole,
    NewRoutine,
    RepoGoal(String),
    RepoLinear(String),
    RepoProtected(String),
    RoleName(String),
    RoleSpendCap(String),
    Routine(String, company::RoutineField),
}

struct Editing {
    field: Field,
    input: Entity<SearchInput>,
    invalid: bool,
}

/// The Companies page's own state; the companies come from the app's
/// [`Companies`] global, so the page always shows what the files say.
pub(crate) struct CompaniesPage {
    /// The Automation and Rules tabs show.
    advanced: bool,
    /// A delete waiting for its second click.
    confirm_delete: Option<String>,
    /// The creation panel, open, and how the new company starts.
    creating: Option<create::Start>,
    editing: Option<Editing>,
    /// The last edit's failure, shown above the page.
    error: Option<String>,
    font: FontConfig,
    /// The repository whose gate settings the page edits; `None` is the
    /// company's own.
    gate_scope: Option<String>,
    /// The members the next handoff edge connects, picked before Add.
    handoff_from: Option<String>,
    handoff_to: Option<String>,
    /// Edits not yet written; controls stay usable, each edit applies to the
    /// file as it is when it runs.
    in_flight: usize,
    /// The ledger the Overview reads today's digest from; never the user's
    /// in tests.
    ledger: Option<PathBuf>,
    /// The open choice list, if any.
    pick: Option<Pick>,
    /// The repository whose overrides the matrix edits; `None` is the
    /// company's own table.
    scope: Option<String>,
    /// The company being edited, by slug.
    selected: Option<String>,
    /// The member whose persona's role text is unfolded.
    persona_shown: Option<String>,
    /// The tab chosen; [`Self::shown_tab`] is the one drawn.
    tab: Tab,
    theme: Theme,
    /// Today's digest of the company the Overview shows.
    today: Option<overview::Today>,
    /// The workflow board's picked run and its timeline.
    workflow: workflow::Picked,
}

impl CompaniesPage {
    pub(crate) fn new(theme: Theme, font: FontConfig) -> Self {
        Self {
            advanced: false,
            confirm_delete: None,
            creating: None,
            editing: None,
            error: None,
            font,
            gate_scope: None,
            handoff_from: None,
            handoff_to: None,
            in_flight: 0,
            ledger: if cfg!(test) {
                None
            } else {
                crate::ledger::path()
            },
            pick: None,
            scope: None,
            persona_shown: None,
            selected: None,
            tab: Tab::default(),
            theme,
            today: None,
            workflow: workflow::Picked::default(),
        }
    }

    pub(crate) fn set_look(&mut self, theme: &Theme, font: &FontConfig) {
        if &self.theme != theme {
            self.theme = theme.clone();
        }
        if &self.font != font {
            self.font = font.clone();
        }
    }

    /// The company being edited: the selected one, else the active one.
    fn current(&self, cx: &App) -> Arc<Company> {
        let all = company::all(cx);
        self.selected
            .as_deref()
            .and_then(|slug| all.iter().find(|company| company.slug == slug).cloned())
            .unwrap_or_else(|| company::active(cx))
    }

    fn file_of(&self, slug: &str, cx: &App) -> Option<PathBuf> {
        Companies::directory(cx).map(|dir| company::file(&dir, slug))
    }

    /// Writes `edit` to the company `slug`'s file off the UI thread, then
    /// reloads the companies.
    pub(super) fn submit(&mut self, slug: &str, edit: Edit, cx: &mut Context<Self>) {
        let Some(path) = self.file_of(slug, cx) else {
            return;
        };
        self.in_flight += 1;
        let task = cx
            .background_executor()
            .spawn(async move { company::edit_file(&path, &edit) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                this.error = result.err().map(|error| company::describe(&error));
                Companies::reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn delete(&mut self, slug: String, cx: &mut Context<Self>) {
        let Some(dir) = Companies::directory(cx) else {
            return;
        };
        self.confirm_delete = None;
        if company::active(cx).slug == slug {
            Companies::choose(company::DEFAULT_SLUG, cx);
        }
        if self.selected.as_deref() == Some(slug.as_str()) {
            self.selected = None;
        }
        self.in_flight += 1;
        let task = cx
            .background_executor()
            .spawn(async move { company::delete(&dir, &slug) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                this.error = result.err().map(|error| company::describe(&error));
                Companies::reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks for `field`'s text in place, starting from `text`.
    pub(super) fn begin(
        &mut self,
        field: Field,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick = None;
        let input = cx.new(SearchInput::new);
        let (font, theme) = (self.font.clone(), self.theme.clone());
        input.update(cx, |input, cx| {
            input.set_appearance(font, theme, cx);
            input.set_text_selected(text, cx);
            input.set_placeholder(placeholder(&field), cx);
        });
        let focus = input.read(cx).focus.clone();
        self.editing = Some(Editing {
            field,
            input,
            invalid: false,
        });
        window.focus(&focus, cx);
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.editing = None;
        // Escape in the creation panel's field closes the panel.
        self.creating = None;
        cx.notify();
    }

    /// Saves the text being asked for, or marks it invalid and keeps asking.
    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        if editing.input.read(cx).is_composing() {
            return;
        }
        let text = editing.input.read(cx).text().trim().to_owned();
        let field = editing.field.clone();
        let slug = self.current(cx).slug.clone();
        let Some(edit) = edit_for(&field, &text, &self.current(cx)) else {
            if field == Field::NewCompany && !text.is_empty() {
                self.editing = None;
                self.create(text, cx);
                return;
            }
            if field == Field::GenerateCompany && !text.is_empty() {
                self.editing = None;
                self.generate(text, cx);
                return;
            }
            if let Some(editing) = &mut self.editing {
                editing.invalid = true;
            }
            cx.notify();
            return;
        };
        self.editing = None;
        self.submit(&slug, edit, cx);
        cx.notify();
    }

    /// The bordered text box for `field` when it is the one being asked for.
    fn field_box(&self, field: &Field) -> Option<Div> {
        let editing = self
            .editing
            .as_ref()
            .filter(|editing| &editing.field == field)?;
        let theme = &self.theme;
        Some(
            div()
                .w(px(260.))
                .border_1()
                .rounded(px(crate::config::corners::control()))
                .border_color(rgb(if editing.invalid {
                    theme.danger()
                } else {
                    theme.active
                }))
                .child(editing.input.clone()),
        )
    }

    /// The text field for `field` when it is the one being asked for.
    pub(super) fn input_for(&self, field: &Field, cx: &mut Context<Self>) -> Option<Div> {
        let field_box = self.field_box(field)?;
        let theme = &self.theme;
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(field_box)
                .child(
                    ui::button(theme, "companies-save", tr("Save"), true)
                        .on_click(cx.listener(|this, _, _, cx| this.commit(cx))),
                )
                .child(
                    ui::button(theme, "companies-cancel", tr("Cancel"), true)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                ),
        )
    }

    /// A value with an Edit button, or its text field while being edited.
    pub(super) fn text_control(
        &self,
        id: impl Into<SharedString>,
        field: Field,
        value: Option<&str>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(input) = self.input_for(&field, cx) {
            return input.into_any_element();
        }
        let theme = &self.theme;
        let text = value.unwrap_or("").to_owned();
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .max_w(px(260.))
                    .truncate()
                    .text_color(rgb(if value.is_some() {
                        theme.foreground
                    } else {
                        theme.subtext()
                    }))
                    .child(value.map_or_else(|| tr("Not set").to_owned(), str::to_owned)),
            )
            .child(
                ui::button(theme, id, tr("Edit"), enabled).when(enabled, |button| {
                    button.on_click(cx.listener(move |this, _, window, cx| {
                        this.begin(field.clone(), &text, window, cx)
                    }))
                }),
            )
            .into_any_element()
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_none() {
            return;
        }
        match event.keystroke.key.as_str() {
            "enter" => {
                self.commit(cx);
                cx.stop_propagation();
            }
            "escape" => {
                self.cancel(cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn render_general(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("General"), None))
            .child(
                ui::row(theme, "companies-name", tr("Name")).control(self.text_control(
                    "companies-name-edit",
                    Field::Name,
                    Some(&company.name),
                    true,
                    cx,
                )),
            )
            .child(
                ui::row(theme, "companies-goal", tr("Goal"))
                    .description(tr(
                        "Added to every dispatch prompt unless a repository sets its own.",
                    ))
                    .control(self.text_control(
                        "companies-goal-edit",
                        Field::Goal,
                        company.goal.as_deref(),
                        true,
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "companies-github", tr("GitHub account")).control(
                    self.text_control(
                        "companies-github-edit",
                        Field::GithubAccount,
                        company.github_account.as_deref(),
                        true,
                        cx,
                    ),
                ),
            )
    }
}

fn placeholder(field: &Field) -> &'static str {
    match field {
        Field::NewCompany => tr("Company name"),
        Field::GenerateCompany => tr("What the company does and how it works"),
        Field::NewRepo => tr("~/src/repo or github.com/owner/repo"),
        Field::RepoProtected(_) => tr("main, release/*"),
        Field::NewRole => tr("Role name"),
        Field::NewMember => tr("Member name"),
        Field::NewRoutine => tr("Routine name"),
        Field::Routine(_, field) => routines::placeholder(*field),
        Field::Gate(_, field) => gates::placeholder(*field),
        Field::Autopilot(field) => autopilot::placeholder(*field),
        Field::BudgetAmount(_) | Field::RoleSpendCap(_) => tr("Amount in USD, empty for none"),
        _ => "",
    }
}

/// The edit saving `text` into `field` of `company`, or `None` when the
/// text is not acceptable there.
pub(in crate::settings_window) fn edit_for(
    field: &Field,
    text: &str,
    company: &Company,
) -> Option<Edit> {
    let text = text.trim();
    let optional = || (!text.is_empty()).then(|| text.to_owned());
    let amount = || -> Option<Option<f64>> {
        if text.is_empty() {
            return Some(None);
        }
        text.trim_start_matches('$')
            .parse::<f64>()
            .ok()
            .filter(|amount| amount.is_finite() && *amount >= 0.)
            .map(Some)
    };
    let id_from = |name: &str, taken: &dyn Fn(&str) -> bool| {
        let base = company::slug_for(name);
        (1..=999)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|id| !taken(id))
    };
    Some(match field {
        Field::NewCompany | Field::GenerateCompany => return None,
        Field::Name => Edit::Name(optional()?),
        Field::AssistantModel => Edit::AssistantModel(match optional() {
            Some(model) if !crate::orchestrator::valid_model(&model) => return None,
            model => model,
        }),
        Field::Goal => Edit::Goal(optional()),
        Field::GithubAccount => Edit::GithubAccount(optional()),
        Field::NewRepo => Edit::AddRepo(optional()?),
        Field::RepoGoal(repo) => Edit::RepoGoal {
            repo: repo.clone(),
            goal: optional(),
        },
        Field::RepoLinear(repo) => Edit::RepoLinear {
            repo: repo.clone(),
            team: optional(),
        },
        Field::RepoProtected(repo) => Edit::RepoProtected {
            repo: repo.clone(),
            globs: text.split(',').map(|glob| glob.trim().to_owned()).collect(),
        },
        Field::NewRole => {
            let name = optional()?;
            Edit::AddRole {
                id: id_from(&name, &|id| company.role(id).is_some())?,
                name,
            }
        }
        Field::RoleName(id) => Edit::RoleName {
            id: id.clone(),
            name: optional()?,
        },
        Field::RoleSpendCap(id) => Edit::RoleSpendCap {
            id: id.clone(),
            cap: amount()?,
        },
        Field::NewMember => {
            let name = optional()?;
            Edit::AddMember {
                id: id_from(&name, &|id| company.member(id).is_some())?,
                role: company.roles.first()?.id.clone(),
                name,
            }
        }
        Field::MemberName(id) => Edit::Member {
            id: id.clone(),
            field: company::MemberField::Name,
            value: Some(optional()?),
        },
        Field::MemberModel(id) => Edit::Member {
            id: id.clone(),
            field: company::MemberField::Model,
            value: optional(),
        },
        Field::MemberProfile(id) => Edit::Member {
            id: id.clone(),
            field: company::MemberField::Profile,
            value: optional().filter(|name| name == company::AUTO || company::valid_name(name)),
        },
        Field::MemberSkills(id) => {
            let value = optional();
            let plain = |names: &str| {
                names
                    .split(',')
                    .map(str::trim)
                    .all(|name| name.is_empty() || company::valid_name(name))
            };
            if value
                .as_deref()
                .is_some_and(|text| text != company::AUTO && !plain(text))
            {
                return None;
            }
            Edit::Member {
                id: id.clone(),
                field: company::MemberField::Skills,
                value,
            }
        }
        Field::MemberHost(id) => Edit::Member {
            id: id.clone(),
            field: company::MemberField::Host,
            value: optional(),
        },
        Field::BudgetAmount(field) => Edit::Budget {
            field: *field,
            amount: amount()?,
        },
        Field::NewRoutine => routines::new_routine(text, company)?,
        Field::Routine(name, field) => routines::edit_for(name, *field, text, company)?,
        Field::Gate(repo, field) => gates::edit_for(repo, *field, text)?,
        Field::Autopilot(field) => autopilot::edit_for(*field, text)?,
    })
}

impl Render for CompaniesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let company = self.current(cx);
        // The digest is read in the background, once per company shown.
        let reads = matches!(self.shown_tab(), Tab::Overview | Tab::Workflow);
        if !company.implicit && self.creating.is_none() && reads {
            self.want_today(&company, false, cx);
        }
        let theme = &self.theme;
        let page = div()
            .flex()
            .flex_col()
            .min_w_0()
            .on_key_down(cx.listener(Self::key))
            .children(self.error.clone().map(|error| {
                div()
                    .debug_selector(|| "companies-error".into())
                    .mt(px(12.))
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.danger()))
                    .child(error)
            }))
            .child(self.render_list(cx));
        if self.creating.is_some() {
            return page.child(self.render_creation(cx));
        }
        if company.implicit {
            let writable = Companies::directory(cx).is_some();
            return page
                .child(
                    div()
                        .debug_selector(|| "companies-empty".into())
                        .mt(px(16.))
                        .p(px(14.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .rounded(px(crate::config::corners::control()))
                        .border_1()
                        .border_color(rgb(theme.active))
                        .bg(rgb(theme.surface))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(rgb(theme.subtext()))
                                .child(tr("A company gives agents roles, a team and shared rules. Start from a ready-made team, or describe yours and let Claude draft it.")),
                        )
                        .child(
                            ui::button(theme, "companies-empty-create", tr("Create a company"), writable)
                                .when(writable, |button| {
                                    button.on_click(cx.listener(|this, _, window, cx| {
                                        this.open_creation(window, cx)
                                    }))
                                }),
                        ),
                )
                .child(ui::section(theme, trk("Permissions"), None))
                .child(
                    div()
                        .py(px(8.))
                        .text_size(rems(11. / 16.))
                        .text_color(rgb(theme.subtext()))
                        .child(tr("The default company uses these levels. Create a company to change them.")),
                )
                .child(self.render_matrix(&company, false, cx));
        }
        page.child(self.render_tabs(cx))
            .child(self.render_tab(&company, cx))
    }
}
