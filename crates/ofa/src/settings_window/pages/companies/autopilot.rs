//! The Companies page's autopilot: the company's mode, kept in the ledger
//! so editing the file never turns it on, and the `[autopilot]` policy the
//! supervised planner follows. Supervised mode only proposes; every action
//! waits for the user's approval in the queue window.
use super::{CompaniesPage, Field};
use crate::{
    autopilot::{self, AutopilotMode},
    company::{
        AutopilotField, Company, Edit, MAX_CONCURRENT, MAX_LABELS, MAX_SNOOZE_MINUTES, MergeMethod,
    },
    i18n::{tr, trk},
    settings_window::ui,
};
use gpui::{prelude::*, *};

impl CompaniesPage {
    pub(super) fn render_autopilot(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let policy = &company.autopilot;
        let labels = policy.ready_labels.join(", ");
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Autopilot"), None))
            .child(
                div()
                    .py(px(4.))
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(tr(
                        "Supervised: the autopilot plans and proposes dispatches, gates, reviews, merges, and due routines; nothing runs until you approve it in the Autopilot window. Auto: the same, but proposals whose actions are all set to auto in the permission matrix run on their own; the rest still wait for you.",
                    )),
            )
            .child(self.autopilot_mode_row(company, cx))
            .child(
                ui::row(theme, "companies-autopilot-labels", tr("Ready labels"))
                    .description(tr(
                        "An open, unblocked issue with one of these labels is ready to dispatch. With none, no issue is.",
                    ))
                    .control(self.text_control(
                        "companies-autopilot-labels-edit",
                        Field::Autopilot(AutopilotField::ReadyLabels),
                        Some(labels.as_str()).filter(|labels| !labels.is_empty()),
                        true,
                        cx,
                    )),
            )
            .child(
                ui::row(theme, "companies-autopilot-concurrent", tr("Agents at once"))
                    .description(tr("Dispatches are proposed only while fewer agents work."))
                    .control(self.text_control(
                        "companies-autopilot-concurrent-edit",
                        Field::Autopilot(AutopilotField::MaxConcurrent),
                        Some(policy.max_concurrent.to_string().as_str()),
                        true,
                        cx,
                    )),
            )
            .child(self.autopilot_merge_row(company, cx))
            .child(self.autopilot_method_row(company, cx))
            .child(
                ui::row(theme, "companies-autopilot-snooze", tr("Snooze rejected proposals"))
                    .description(tr("Minutes before a rejected proposal may be proposed again."))
                    .control(self.text_control(
                        "companies-autopilot-snooze-edit",
                        Field::Autopilot(AutopilotField::SnoozeMinutes),
                        Some(policy.snooze_minutes.to_string().as_str()),
                        true,
                        cx,
                    )),
            )
    }

    fn autopilot_mode_row(&self, company: &Company, cx: &mut Context<Self>) -> ui::Row {
        let options: Vec<(AutopilotMode, &'static str)> = AutopilotMode::ALL
            .iter()
            .map(|mode| (*mode, tr(mode.label())))
            .collect();
        let slug = company.slug.clone();
        let view = cx.entity().downgrade();
        ui::row(&self.theme, "companies-autopilot-mode", tr("Mode")).control(ui::segmented(
            &self.theme,
            "companies-autopilot-mode-control",
            &options,
            Some(autopilot::mode(company, cx)),
            true,
            move |mode, _, cx| {
                let result = autopilot::set_mode(&slug, mode, cx);
                let _ = view.update(cx, |this, cx| {
                    this.error = result.err().map(|error| error.to_string());
                    cx.notify();
                });
            },
        ))
    }

    fn autopilot_merge_row(&self, company: &Company, cx: &mut Context<Self>) -> ui::Row {
        let slug = company.slug.clone();
        let on = company.autopilot.allow_merge;
        ui::row(
            &self.theme,
            "companies-autopilot-merge",
            tr("Propose merges"),
        )
        .description(tr(
            "Proposes merging a run's pull request once its review is approved.",
        ))
        .control(
            ui::toggle(&self.theme, "companies-autopilot-merge-toggle", on, true).on_click(
                cx.listener(move |this, _, _, cx| {
                    let edit = Edit::Autopilot {
                        field: AutopilotField::AllowMerge,
                        value: Some((!on).to_string()),
                    };
                    this.submit(&slug, edit, cx);
                }),
            ),
        )
    }

    fn autopilot_method_row(&self, company: &Company, cx: &mut Context<Self>) -> ui::Row {
        let options: Vec<(MergeMethod, &'static str)> = MergeMethod::ALL
            .iter()
            .map(|method| (*method, tr(method.label())))
            .collect();
        let slug = company.slug.clone();
        let view = cx.entity().downgrade();
        ui::row(
            &self.theme,
            "companies-autopilot-method",
            tr("Merge method"),
        )
        .control(ui::segmented(
            &self.theme,
            "companies-autopilot-method-control",
            &options,
            Some(company.autopilot.merge_method),
            true,
            move |method, _, cx| {
                let edit = Edit::Autopilot {
                    field: AutopilotField::MergeMethod,
                    value: Some(method.key().to_owned()),
                };
                let _ = view.update(cx, |this, cx| this.submit(&slug, edit, cx));
            },
        ))
    }
}

/// What an autopilot text field asks for.
pub(super) fn placeholder(field: AutopilotField) -> &'static str {
    match field {
        AutopilotField::ReadyLabels => tr("ready, agent"),
        AutopilotField::MaxConcurrent => "2",
        AutopilotField::SnoozeMinutes => "60",
        AutopilotField::AllowMerge | AutopilotField::MergeMethod => "",
    }
}

/// The edit saving `text` into autopilot setting `field`, or `None` when
/// the text is not acceptable there. Empty labels mean no issue is ready;
/// an empty number restores the default.
pub(super) fn edit_for(field: AutopilotField, text: &str) -> Option<Edit> {
    let text = text.trim();
    let number = |max: u32| text.is_empty() || text.parse::<u32>().is_ok_and(|n| n <= max);
    let acceptable = match field {
        AutopilotField::ReadyLabels => {
            text.split(',')
                .filter(|label| !label.trim().is_empty())
                .count()
                <= MAX_LABELS
        }
        AutopilotField::MaxConcurrent => number(MAX_CONCURRENT),
        AutopilotField::SnoozeMinutes => number(MAX_SNOOZE_MINUTES),
        AutopilotField::AllowMerge | AutopilotField::MergeMethod => false,
    };
    let value = match field {
        AutopilotField::ReadyLabels => Some(text.to_owned()),
        _ => (!text.is_empty()).then(|| text.to_owned()),
    };
    acceptable.then_some(Edit::Autopilot { field, value })
}
