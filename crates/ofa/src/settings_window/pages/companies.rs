//! Settings › Companies: create, rename, choose, and delete companies, and
//! edit the chosen file's repositories, roles, members, budgets, and
//! permission matrix, with an indented organization chart. Every change is
//! a typed [`Edit`] written off the UI thread by `company::edit_file`, which
//! keeps the file's comments and refuses a change that would not load;
//! "Open TOML" is the fallback for everything else.
mod autopilot;
mod gates;
mod handoffs;
mod matrix;
mod people;
mod picker;
mod routines;

#[cfg(test)]
pub(in crate::settings_window) use handoffs::new_handoff;

use super::super::ui;
use crate::{
    company::{self, Companies, Company, Edit},
    config::{FontConfig, Theme},
    i18n::{tr, trf, trk},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use picker::Pick;
use std::{path::PathBuf, sync::Arc};

/// A text the page is asking for, and what saving it does.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::settings_window) enum Field {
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
    RepoJira(String),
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
    /// A delete waiting for its second click.
    confirm_delete: Option<String>,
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
    /// The template a new company starts from, by id; `None` is a blank one.
    new_template: Option<String>,
    /// The open choice list, if any.
    pick: Option<Pick>,
    /// The repository whose overrides the matrix edits; `None` is the
    /// company's own table.
    scope: Option<String>,
    /// The company being edited, by slug.
    selected: Option<String>,
    theme: Theme,
}

impl CompaniesPage {
    pub(crate) fn new(theme: Theme, font: FontConfig) -> Self {
        Self {
            confirm_delete: None,
            editing: None,
            error: None,
            font,
            gate_scope: None,
            handoff_from: None,
            handoff_to: None,
            in_flight: 0,
            new_template: None,
            pick: None,
            scope: None,
            selected: None,
            theme,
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

    fn create(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(dir) = Companies::directory(cx) else {
            return;
        };
        self.in_flight += 1;
        let template = self.new_template.clone();
        let task = cx.background_executor().spawn(async move {
            match template
                .as_deref()
                .map(company::Template::parse)
                .transpose()?
            {
                Some(template) => company::create_from(&dir, &name, &template.text(&name)),
                None => company::create(&dir, &name),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                match result {
                    Ok((slug, _)) => {
                        this.error = None;
                        Companies::choose(&slug, cx);
                        this.selected = Some(slug);
                    }
                    Err(error) => this.error = Some(company::describe(&error)),
                }
                Companies::reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Has the assistant draft a company from `description` off the UI
    /// thread, then saves and chooses it. The text is the user's own, sent
    /// because they asked for this.
    fn generate(&mut self, description: String, cx: &mut Context<Self>) {
        let Some(dir) = Companies::directory(cx) else {
            return;
        };
        self.in_flight += 1;
        let task = cx.background_executor().spawn(async move {
            let (name, text) =
                company::generate(&description, None, crate::orchestrator::linear::ask)?;
            company::create_from(&dir, &name, &text)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                match result {
                    Ok((slug, _)) => {
                        this.error = None;
                        Companies::choose(&slug, cx);
                        this.selected = Some(slug);
                    }
                    Err(error) => this.error = Some(company::describe(&error)),
                }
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

    /// The text field for `field` when it is the one being asked for.
    pub(super) fn input_for(&self, field: &Field, cx: &mut Context<Self>) -> Option<Div> {
        let editing = self
            .editing
            .as_ref()
            .filter(|editing| &editing.field == field)?;
        let theme = &self.theme;
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .w(px(260.))
                        .border_1()
                        .rounded(px(crate::config::corners::CONTROL))
                        .border_color(rgb(if editing.invalid {
                            theme.ink(0xd96b6b)
                        } else {
                            theme.active
                        }))
                        .child(editing.input.clone()),
                )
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

    fn render_list(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let writable = Companies::directory(cx).is_some();
        let active = company::active(cx);
        let current = self.current(cx);
        let mut list = div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Companies"), None))
            .child(
                ui::row(theme, "companies-list", tr("Companies")).description(
                    match Companies::directory(cx) {
                        Some(dir) => dir.display().to_string(),
                        None => tr("Companies are unavailable in this window.").to_owned(),
                    },
                ),
            );
        for (index, entry) in company::all(cx).into_iter().enumerate() {
            list = list.child(self.company_row(index, &entry, &active, &current, writable, cx));
        }
        let template_label = self
            .new_template
            .as_deref()
            .and_then(|id| company::Template::parse(id).ok())
            .map_or_else(
                || tr("Blank company").to_owned(),
                |template| template.id.to_owned(),
            );
        let template_choices: Vec<picker::Choice> =
            std::iter::once((None, tr("Blank company").to_owned()))
                .chain(company::TEMPLATES.iter().map(|template| {
                    (
                        Some(template.id.to_owned()),
                        format!("{} \u{b7} {}", template.id, tr(template.summary)),
                    )
                }))
                .collect();
        let template_row = ui::row(theme, "companies-template", tr("Start from"))
            .description(tr(
                "Pick a ready-made team for the kind of work, or a blank company.",
            ))
            .control(self.choice_button(
                "companies-template-button".into(),
                picker::Target::NewTemplate,
                template_label,
                template_choices,
                cx,
            ));
        let new_row = ui::row(theme, "companies-new", tr("New company"))
            .description(tr("Creates a company file beside the GUI configuration."));
        let new_row = match self.input_for(&Field::NewCompany, cx) {
            Some(input) => new_row.control(input),
            None => new_row.control(
                ui::button(theme, "companies-new-button", tr("New company"), writable).when(
                    writable,
                    |button| {
                        button.on_click(cx.listener(|this, _, window, cx| {
                            this.begin(Field::NewCompany, "", window, cx)
                        }))
                    },
                ),
            ),
        };
        let generate_row = ui::row(theme, "companies-generate", tr("Generate with AI"))
            .description(tr(
                "Describe the business and how it works; Claude drafts the roles and agents.",
            ));
        let generate_row = match self.input_for(&Field::GenerateCompany, cx) {
            Some(input) => generate_row.control(input),
            None => generate_row.control(
                ui::button(
                    theme,
                    "companies-generate-button",
                    tr("Generate with AI"),
                    writable,
                )
                .when(writable, |button| {
                    button.on_click(cx.listener(|this, _, window, cx| {
                        this.begin(Field::GenerateCompany, "", window, cx)
                    }))
                }),
            ),
        };
        list.child(template_row)
            .child(new_row)
            .child(generate_row)
            .children(company::skipped(cx).into_iter().map(|problem| {
                div()
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.ink(0xd96b6b)))
                    .child(problem)
            }))
    }

    fn company_row(
        &self,
        index: usize,
        entry: &Arc<Company>,
        active: &Company,
        current: &Company,
        writable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let slug = entry.slug.clone();
        let is_active = entry.slug == active.slug;
        let mut row = ui::row(
            theme,
            format!("companies-company-{}", entry.slug),
            entry.display_name().to_owned(),
        )
        .description(if entry.implicit {
            tr("Used while no company is chosen; changes nothing.").to_owned()
        } else {
            trf(
                "{} \u{b7} {} member(s) \u{b7} {} repo(s)",
                &[&entry.slug, &entry.agents.len(), &entry.repos.len()],
            )
        });
        row = row.control(if is_active {
            div()
                .text_size(rems(11. / 16.))
                .text_color(rgb(theme.primary()))
                .child(tr("Active"))
                .into_any_element()
        } else {
            let use_slug = slug.clone();
            ui::button(theme, format!("companies-use-{index}"), tr("Use"), true)
                .on_click(cx.listener(move |_, _, _, cx| Companies::choose(&use_slug, cx)))
                .into_any_element()
        });
        let selected = entry.slug == current.slug;
        let edit_slug = slug.clone();
        row = row.control(
            ui::button(
                theme,
                format!("companies-select-{index}"),
                tr("Edit"),
                !selected,
            )
            .when(!selected, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = Some(edit_slug.clone());
                    this.scope = None;
                    this.editing = None;
                    cx.notify();
                }))
            }),
        );
        if entry.implicit || !writable {
            return div().id(("companies-row", index)).child(row);
        }
        // The file's `name` changes, never its slug: the slug names the
        // company's files and history, which a rename must not orphan.
        let (rename_slug, current_name) = (slug.clone(), entry.name.clone());
        row = row.control(
            ui::button(
                theme,
                format!("companies-rename-{index}"),
                tr("Rename"),
                true,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selected = Some(rename_slug.clone());
                this.scope = None;
                this.begin(Field::Name, &current_name, window, cx);
            })),
        );
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(path) = self.file_of(&slug, cx) {
            row = row.control(
                ui::button(
                    theme,
                    format!("companies-open-{index}"),
                    tr("Open TOML"),
                    true,
                )
                .on_click(move |_, _, cx| super::open_path(false, path.clone(), cx)),
            );
        }
        let confirming = self.confirm_delete.as_deref() == Some(slug.as_str());
        row = row.control(
            ui::button(
                theme,
                format!("companies-delete-{index}"),
                if confirming {
                    tr("Confirm delete")
                } else {
                    tr("Delete")
                },
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.confirm_delete.as_deref() == Some(slug.as_str()) {
                    this.delete(slug.clone(), cx);
                } else {
                    this.confirm_delete = Some(slug.clone());
                }
                cx.notify();
            })),
        );
        div().id(("companies-row", index)).child(row)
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
        Field::Goal => Edit::Goal(optional()),
        Field::GithubAccount => Edit::GithubAccount(optional()),
        Field::NewRepo => Edit::AddRepo(optional()?),
        Field::RepoGoal(repo) => Edit::RepoGoal {
            repo: repo.clone(),
            goal: optional(),
        },
        Field::RepoJira(repo) => Edit::RepoJira {
            repo: repo.clone(),
            project: optional(),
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
                    .text_color(rgb(theme.ink(0xd96b6b)))
                    .child(error)
            }))
            .child(self.render_list(cx));
        if company.implicit {
            return page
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
        page.child(self.render_general(&company, cx))
            .child(self.render_repos(&company, cx))
            .child(self.render_roles(&company, cx))
            .child(self.render_members(&company, cx))
            .child(self.render_org(&company))
            .child(self.render_budgets(&company, cx))
            .child(self.render_handoffs(&company, cx))
            .child(self.render_routines(&company, cx))
            .child(self.render_gates(&company, cx))
            .child(self.render_autopilot(&company, cx))
            .child(ui::section(theme, trk("Permissions"), None))
            .child(self.render_scope(&company, cx))
            .child(self.render_matrix(&company, true, cx))
    }
}
