//! The dispatch dialog's framing choices: a bundled persona whose role goes
//! ahead of the prompt, and whether the prompt names the item's parent and
//! blockers.

use super::{Dialog, OrchestratorView};
use crate::{
    config::corners,
    i18n::{tr, trf},
    orchestrator::Item,
    personas,
    toggles::checkbox,
};
use gpui::{prelude::*, *};

impl OrchestratorView {
    /// "No persona" and every bundled persona, with the chosen one's summary.
    pub(super) fn render_personas(&self, dialog: &Dialog, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let choices = std::iter::once((None, tr("No persona")))
            .chain(personas::all().iter().map(|p| (Some(p.id), tr(p.name))));
        let chips = div()
            .flex()
            .flex_wrap()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(corners::control()))
            .bg(rgb(theme.surface))
            .children(choices.map(|(id, name)| {
                let on = id == dialog.persona;
                let selector = format!("orchestrator-persona-{}", id.unwrap_or("none"));
                div()
                    .id(SharedString::from(selector.clone()))
                    .debug_selector(move || selector.clone())
                    .px_3()
                    .py(px(3.))
                    .rounded(px(corners::small()))
                    .cursor_pointer()
                    .when(on, |el| el.bg(rgb(theme.background)))
                    .text_size(look.small())
                    .text_color(rgb(if on { theme.foreground } else { theme.muted }))
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(dialog) = &mut this.dialog {
                            dialog.persona = id;
                        }
                        cx.notify();
                    }))
            }));
        let summary = dialog
            .persona
            .and_then(personas::find)
            .map(|persona| look.muted(tr(persona.description)));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(chips)
            .children(summary)
            .into_any_element()
    }

    /// The switch that adds the item's parent and blockers to the prompt.
    pub(super) fn render_context_toggle(
        &self,
        dialog: &Dialog,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let related = usize::from(item.parent_id.is_some()) + item.blocked_by.len();
        let hint = match (item.parent_id.is_some(), item.blocked_by.len()) {
            (false, 0) => tr("This item has no parent or blockers.").to_owned(),
            (true, 0) => tr("Its parent issue").to_owned(),
            (false, blockers) => trf("{} blocking issue(s)", &[&blockers]),
            (true, blockers) => trf("Its parent and {} blocking issue(s)", &[&blockers]),
        };
        div()
            .id("orchestrator-dispatch-context")
            .debug_selector(|| "orchestrator-dispatch-context".into())
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .text_size(look.small())
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(dialog) = &mut this.dialog {
                    dialog.context = !dialog.context;
                }
                cx.notify();
            }))
            .child(checkbox(theme, look.ui.size, dialog.context))
            .child(
                div()
                    .flex_none()
                    .child(tr("Include parent and blocker issues")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(if related == 0 {
                        theme.muted
                    } else {
                        theme.subtext()
                    }))
                    .child(hint),
            )
            .into_any_element()
    }
}
