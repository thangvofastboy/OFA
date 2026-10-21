//! The Companies page's handoffs: who takes over a member's finished run.
//! Each edge is a line with Remove, and one row adds an edge between two
//! members picked from lists.
use super::{CompaniesPage, picker::Target};
use crate::{
    company::{Company, Edit},
    i18n::{tr, trk},
    settings_window::ui,
};
use gpui::{prelude::*, *};

impl CompaniesPage {
    pub(super) fn render_handoffs(&self, company: &Company, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let name = |id: &str| {
            company
                .member(id)
                .map_or_else(|| id.to_owned(), |member| member.name.clone())
        };
        let mut section = div()
            .flex()
            .flex_col()
            .child(ui::section(theme, trk("Handoffs"), None))
            .child(
                div()
                    .py(px(4.))
                    .text_size(rems(11. / 16.))
                    .text_color(rgb(theme.subtext()))
                    .child(tr(
                        "When the first member's run finishes and its gates pass, the autopilot proposes the second member to review it. Nothing starts until the proposal is approved.",
                    )),
            );
        for (index, edge) in company.handoffs.iter().enumerate() {
            section = section.child(
                ui::row(
                    theme,
                    format!("companies-handoff-{index}"),
                    format!("{} \u{2192} {}", name(&edge.from), name(&edge.to)),
                )
                .control(self.remove_button(
                    format!("companies-handoff-remove-{index}"),
                    Edit::RemoveHandoff {
                        from: edge.from.clone(),
                        to: edge.to.clone(),
                    },
                    cx,
                )),
            );
        }
        let members = |none: &'static str| -> Vec<(Option<String>, String)> {
            std::iter::once((None, tr(none).to_owned()))
                .chain(
                    company
                        .agents
                        .iter()
                        .map(|member| (Some(member.id.clone()), member.name.clone())),
                )
                .collect()
        };
        let label = |picked: &Option<String>, none: &'static str| {
            picked
                .as_deref()
                .and_then(|id| company.member(id))
                .map_or_else(|| tr(none).to_owned(), |member| member.name.clone())
        };
        let ready = new_handoff(
            self.handoff_from.as_deref(),
            self.handoff_to.as_deref(),
            company,
        );
        let slug = company.slug.clone();
        section.child(
            ui::row(theme, "companies-handoff-new", tr("Add handoff"))
                .control(self.choice_button(
                    "companies-handoff-from".into(),
                    Target::HandoffFrom,
                    label(&self.handoff_from, "From"),
                    members("From"),
                    cx,
                ))
                .control(self.choice_button(
                    "companies-handoff-to".into(),
                    Target::HandoffTo,
                    label(&self.handoff_to, "To"),
                    members("To"),
                    cx,
                ))
                .control(
                    ui::button(theme, "companies-handoff-add", tr("Add"), ready.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(edit) = new_handoff(
                                this.handoff_from.as_deref(),
                                this.handoff_to.as_deref(),
                                &this.current(cx),
                            ) {
                                this.handoff_from = None;
                                this.handoff_to = None;
                                this.submit(&slug, edit, cx);
                            }
                        })),
                ),
        )
    }
}

/// The edit adding an edge between the picked members, or `None` when one
/// is missing, they are the same, the edge exists, or `to` may not dispatch.
pub(in crate::settings_window) fn new_handoff(
    from: Option<&str>,
    to: Option<&str>,
    company: &Company,
) -> Option<Edit> {
    let (from, to) = (from?, to?);
    let may_dispatch = company
        .member(to)
        .and_then(|member| company.role(&member.role))
        .is_some_and(|role| role.permissions.dispatch);
    let known = company.member(from).is_some() && may_dispatch;
    let exists = company
        .handoffs
        .iter()
        .any(|edge| edge.from == from && edge.to == to);
    (from != to && known && !exists).then(|| Edit::AddHandoff {
        from: from.to_owned(),
        to: to.to_owned(),
    })
}
