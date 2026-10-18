//! The Companies page's routines: each one's schedule with its next run,
//! the dispatch it offers when due, a switch, and Run now, which opens the
//! filled-in dispatch dialog in the main window for the user to confirm.
use super::{CompaniesPage, Field, picker::Target};
use crate::{
    company::{CatchUp, Company, Edit, Routine, RoutineField},
    i18n::{tr, trf, trk},
    personas,
    routines::{ItemQuery, Schedule},
    settings_window::ui,
    teleport::AgentKind,
};
use chrono::Local;
use gpui::{prelude::*, *};

/// The schedule a new routine starts with: weekdays at nine.
const NEW_SCHEDULE: &str = "0 9 * * 1-5";

impl CompaniesPage {
    pub(super) fn render_routines(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut section = div()
            .flex()
            .flex_col()
            .child(ui::section(theme, tr("Routines"), None))
            .child(
                div()
                    .py(px(4.))
                    .text_size(px(11.))
                    .text_color(rgb(theme.subtext()))
                    .child(tr(
                        "When a routine of the active company comes due, herdr-vgui offers its dispatch dialog filled in; nothing starts until you confirm it.",
                    )),
            );
        for (index, routine) in company.routines.iter().enumerate() {
            section = section.child(self.routine_rows(index, company, routine, cx));
        }
        section.child(self.add_row(
            "companies-routine-add",
            trk("Add routine"),
            Field::NewRoutine,
            None,
            cx,
        ))
    }

    fn routine_rows(
        &self,
        index: usize,
        company: &Company,
        routine: &Routine,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let name = routine.name.clone();
        let slug = company.slug.clone();
        let template = &routine.template;
        let next = if routine.enabled {
            let now = Local::now();
            match routine.cron.next_after(&now) {
                Some(next) => trf("Next run {}", &[&crate::routines::next_run(&next, &now)]),
                None => tr("Never runs").to_owned(),
            }
        } else {
            tr("Off").to_owned()
        };
        let enabled = routine.enabled;
        let (toggle_slug, toggle_name) = (slug.clone(), name.clone());
        let (run_slug, run_name) = (slug.clone(), name.clone());
        let header = ui::row(theme, format!("companies-routine-{index}"), name.clone())
            .description(format!("{} \u{b7} {next}", routine.cron))
            .control(
                ui::toggle(
                    theme,
                    format!("companies-routine-enabled-{index}"),
                    enabled,
                    true,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let edit = Edit::RoutineEnabled {
                        name: toggle_name.clone(),
                        enabled: !enabled,
                    };
                    this.submit(&toggle_slug, edit, cx);
                })),
            )
            .control(
                ui::button(
                    theme,
                    format!("companies-routine-run-{index}"),
                    tr("Run now"),
                    true,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.error = crate::routines::run_now(&run_slug, &run_name, cx)
                        .err()
                        .map(|error| error.to_string());
                    cx.notify();
                })),
            )
            .control(self.remove_button(
                format!("companies-routine-remove-{index}"),
                Edit::RemoveRoutine(name.clone()),
                cx,
            ));
        let members: Vec<(Option<String>, String)> =
            std::iter::once((None, tr("No member").to_owned()))
                .chain(
                    company
                        .agents
                        .iter()
                        .map(|member| (Some(member.id.clone()), member.name.clone())),
                )
                .collect();
        let member_label = template
            .member
            .as_deref()
            .and_then(|id| company.member(id))
            .map_or_else(|| tr("No member").to_owned(), |member| member.name.clone());
        let personas: Vec<(Option<String>, String)> =
            std::iter::once((None, tr("No persona").to_owned()))
                .chain(
                    personas::all()
                        .iter()
                        .map(|persona| (Some(persona.id.to_owned()), tr(persona.name).to_owned())),
                )
                .collect();
        let persona_label = template.persona.and_then(personas::find).map_or_else(
            || tr("No persona").to_owned(),
            |persona| tr(persona.name).to_owned(),
        );
        let kinds: Vec<(Option<String>, String)> =
            std::iter::once((None, tr("Any agent").to_owned()))
                .chain(
                    AgentKind::ALL
                        .iter()
                        .map(|kind| (Some(kind.name().to_owned()), kind.name().to_owned())),
                )
                .collect();
        let kind_label = template
            .kind
            .map_or_else(|| tr("Any agent").to_owned(), |kind| kind.name().to_owned());
        let catch_up = {
            let view = cx.entity().downgrade();
            let (slug, name) = (slug.clone(), name.clone());
            let options: Vec<(CatchUp, &'static str)> = CatchUp::ALL
                .iter()
                .map(|catch_up| (*catch_up, catch_up.label()))
                .collect();
            ui::segmented(
                theme,
                "companies-routine-catch-up",
                &options,
                Some(routine.catch_up),
                true,
                move |catch_up, _, cx| {
                    let edit = Edit::Routine {
                        name: name.clone(),
                        field: RoutineField::CatchUp,
                        value: (catch_up != CatchUp::Skip).then(|| catch_up.key().to_owned()),
                    };
                    let _ = view.update(cx, |this, cx| this.submit(&slug, edit, cx));
                },
            )
        };
        div()
            .id(("companies-routine", index))
            .child(header)
            .child(
                self.routine_text(
                    (index, &name),
                    "name",
                    trk("Name"),
                    RoutineField::Name,
                    Some(&routine.name),
                    cx,
                )
                .description(tr("`herdr-vgui routine run NAME` opens it by this name.")),
            )
            .child(
                self.routine_text(
                    (index, &name),
                    "cron",
                    trk("Schedule"),
                    RoutineField::Cron,
                    Some(routine.cron.text()),
                    cx,
                )
                .description(tr(
                    "Minute, hour, day of month, month, day of week, in local time; for example 0 9 * * 1-5.",
                )),
            )
            .child(
                self.routine_text(
                    (index, &name),
                    "repo",
                    trk("Repository"),
                    RoutineField::Repo,
                    template.repo.as_deref(),
                    cx,
                )
                .description(tr(
                    "Checkout path or remote; the focused workspace's repository when not set.",
                )),
            )
            .child(
                self.routine_text(
                    (index, &name),
                    "issue",
                    trk("Issue"),
                    RoutineField::Issue,
                    template.issue.as_deref(),
                    cx,
                )
                .description(tr(
                    "An item number such as #123, label:NAME, or words in the title; you pick the item when not set.",
                )),
            )
            .child(
                self.routine_text(
                    (index, &name),
                    "prompt",
                    trk("Instructions"),
                    RoutineField::Prompt,
                    Some(template.prompt.as_str()).filter(|prompt| !prompt.is_empty()),
                    cx,
                )
                .description(tr("Appended to the item's prompt.")),
            )
            .child(
                ui::row(
                    theme,
                    format!("companies-routine-who-{index}"),
                    tr("Member, persona, and agent"),
                )
                .control(self.choice_button(
                    format!("companies-routine-member-{index}").into(),
                    Target::Routine(name.clone(), RoutineField::Member),
                    member_label,
                    members,
                    cx,
                ))
                .control(self.choice_button(
                    format!("companies-routine-persona-{index}").into(),
                    Target::Routine(name.clone(), RoutineField::Persona),
                    persona_label,
                    personas,
                    cx,
                ))
                .control(self.choice_button(
                    format!("companies-routine-kind-{index}").into(),
                    Target::Routine(name.clone(), RoutineField::Kind),
                    kind_label,
                    kinds,
                    cx,
                )),
            )
            .child(self.routine_text(
                (index, &name),
                "model",
                trk("Model"),
                RoutineField::Model,
                template.model.as_deref(),
                cx,
            ))
            .child(self.routine_text(
                (index, &name),
                "host",
                trk("Host"),
                RoutineField::Host,
                template.host.as_deref(),
                cx,
            ))
            .child(
                ui::row(
                    theme,
                    format!("companies-routine-missed-{index}"),
                    tr("Missed runs"),
                )
                .description(tr("Runs due while herdr-vgui was closed."))
                .control(catch_up),
            )
    }
}

impl CompaniesPage {
    /// A routine's text setting with its Edit button, or its field.
    fn routine_text(
        &self,
        (index, name): (usize, &str),
        id: &str,
        title: &'static str,
        field: RoutineField,
        value: Option<&str>,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        ui::row(
            &self.theme,
            format!("companies-routine-{id}-{index}"),
            tr(title),
        )
        .control(self.text_control(
            format!("companies-routine-{id}-edit-{index}"),
            Field::Routine(name.to_owned(), field),
            value,
            true,
            cx,
        ))
    }
}

/// What a routine's text field asks for.
pub(super) fn placeholder(field: RoutineField) -> &'static str {
    match field {
        RoutineField::Cron => tr("0 9 * * 1-5"),
        RoutineField::Repo => tr("~/src/repo or github.com/owner/repo"),
        RoutineField::Issue => tr("label:ready or #123"),
        RoutineField::Name => tr("Routine name"),
        _ => "",
    }
}

/// The edit saving `text` into `field` of the routine `name`, or `None`
/// when the text is not acceptable there: a schedule that does not parse,
/// an empty name, or a name another routine has.
pub(super) fn edit_for(
    name: &str,
    field: RoutineField,
    text: &str,
    company: &Company,
) -> Option<Edit> {
    let text = text.trim();
    let value = (!text.is_empty()).then(|| text.to_owned());
    let acceptable = match field {
        RoutineField::Cron => Schedule::parse(text).is_ok(),
        RoutineField::Name => !text.is_empty() && (text == name || company.routine(text).is_none()),
        RoutineField::Issue => value.is_none() || ItemQuery::parse(text).is_some(),
        RoutineField::Model => value
            .as_deref()
            .is_none_or(crate::orchestrator::valid_model),
        _ => true,
    };
    if !acceptable {
        return None;
    }
    Some(Edit::Routine {
        name: name.to_owned(),
        field,
        value,
    })
}

/// The edit adding a routine named `text`, or `None` for an empty name or
/// one already taken.
pub(super) fn new_routine(text: &str, company: &Company) -> Option<Edit> {
    let name = text.trim();
    if name.is_empty() || company.routine(name).is_some() {
        return None;
    }
    Some(Edit::AddRoutine {
        name: name.to_owned(),
        cron: NEW_SCHEDULE.to_owned(),
    })
}
