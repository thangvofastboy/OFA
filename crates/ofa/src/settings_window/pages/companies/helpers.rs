//! What the page shows that only the file or the command line used to:
//! whether a run's work needs an approved review before it is merged
//! (`review_gate`), the `[assistant]` helper model that condenses and
//! classifies for the company's agents, and a member persona's role text,
//! as `ofa persona show` prints it.
use super::{CompaniesPage, Field, ui};
use crate::{
    company::{Company, DEFAULT_ASSISTANT_MODEL, Edit},
    i18n::{tr, trk},
};
use gpui::{prelude::*, *};

/// Characters of a persona's role text shown before it is cut.
const ROLE_TEXT: usize = 4_000;

impl CompaniesPage {
    /// Unfolds or folds member `id`'s persona role text.
    pub(super) fn persona_toggle(
        &self,
        index: usize,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let shown = self.persona_shown.as_deref() == Some(id);
        let id = id.to_owned();
        ui::button(
            &self.theme,
            format!("companies-member-persona-text-{index}"),
            if shown {
                tr("Hide role")
            } else {
                tr("View role")
            },
            true,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.persona_shown = (!shown).then(|| id.clone());
            cx.notify();
        }))
    }

    /// A persona's role text, as the agent receives it.
    pub(super) fn persona_body(&self, persona: &crate::personas::Persona) -> Div {
        let theme = &self.theme;
        let text: String = persona.body.chars().take(ROLE_TEXT).collect();
        div()
            .debug_selector(|| "companies-member-persona-body".into())
            .my(px(6.))
            .p(px(10.))
            .rounded(px(crate::config::corners::control()))
            .bg(rgb(theme.surface))
            .border_1()
            .border_color(rgb(theme.active))
            .text_size(rems(12. / 16.))
            .text_color(rgb(theme.subtext()))
            .whitespace_normal()
            .child(text)
    }

    pub(super) fn render_review_gate(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (slug, on) = (company.slug.clone(), company.review_gate);
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Review"), None))
            .child(
                ui::row(theme, "companies-review-gate", tr("Review before merge"))
                    .description(tr(
                        "A run's work is merged only after a reviewer approves it.",
                    ))
                    .control(
                        ui::toggle(theme, "companies-review-gate-toggle", on, true).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.submit(&slug, Edit::ReviewGate(!on), cx)
                            }),
                        ),
                    ),
            )
    }

    pub(super) fn render_assistant(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (slug, on) = (company.slug.clone(), company.assistant.enabled);
        div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Helper model"), None))
            .child(
                ui::row(theme, "companies-assistant", tr("Use a helper model"))
                    .description(tr(
                        "A small model filters, classifies and summarizes so the main agents spend less.",
                    ))
                    .control(
                        ui::toggle(theme, "companies-assistant-toggle", on, true).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.submit(&slug, Edit::AssistantEnabled(!on), cx)
                            }),
                        ),
                    ),
            )
            .when(on, |section| {
                section.child(
                    ui::row(theme, "companies-assistant-model", tr("Helper model"))
                        .description(tr("Empty uses the default."))
                        .control(self.text_control(
                            "companies-assistant-model-edit",
                            Field::AssistantModel,
                            Some(company.assistant.model.as_deref().unwrap_or(DEFAULT_ASSISTANT_MODEL)),
                            true,
                            cx,
                        )),
                )
            })
    }
}
