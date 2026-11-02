//! The Agent tab's gate bar, beside the review bar: a chip per gate with
//! its state and round, Run gates, the step waiting for the user's
//! confirmation, and the one-time e2e setup instructions.
use super::super::{
    OrchestratorView,
    look::{GREEN, RED, YELLOW},
};
use crate::{
    gates::{GateKind, GateState},
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

impl OrchestratorView {
    pub(in super::super) fn render_gate_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let run = self.timeline.current_run()?.to_owned();
        let settings = self.repo_gates(cx);
        let shown: Vec<(GateKind, GateState)> = GateKind::ALL
            .into_iter()
            .map(|kind| (kind, self.gate_state(&run, kind)))
            .filter(|(kind, state)| kind.enabled(&settings) || *state != GateState::Pending)
            .collect();
        if shown.is_empty() {
            return None;
        }
        let look = &self.look;
        let busy = self.gates_busy(&run);
        let mut bar = div()
            .id("gate-bar")
            .debug_selector(|| "gate-bar".into())
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(look.label(tr("GATES")));
        for (kind, state) in shown {
            bar = bar.child(self.gate_chip(kind, &state));
        }
        if settings.any() && !busy {
            let start = run.clone();
            bar = bar.child(
                look.button("gate-run", tr("Run gates"), false)
                    .debug_selector(|| "gate-run".into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(refusal) =
                            this.start_gates(&start, None, crate::policy::Actor::User, true, cx)
                        {
                            this.report(refusal.into(), cx);
                        }
                        cx.notify();
                    })),
            );
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(bar)
                .children(self.render_gate_question(&run, cx))
                .children(self.render_gate_setup(cx)),
        )
    }

    fn gate_chip(&self, kind: GateKind, state: &GateState) -> Div {
        let look = &self.look;
        let hue = match state {
            GateState::Passed { .. } => Some(GREEN),
            GateState::Failed { .. } | GateState::Error { .. } => Some(RED),
            GateState::Waiting => Some(YELLOW),
            _ => None,
        };
        let text = format!("{}: {}", tr(kind.label()), state.label());
        let selector = format!("gate-{}", kind.key());
        let chip = match hue {
            Some(hue) => look.badge(text, hue).text_size(look.small()),
            None => look.chip(text),
        };
        chip.debug_selector(move || selector.clone())
    }

    fn render_gate_question(&self, run: &str, cx: &mut Context<Self>) -> Option<Div> {
        let (kind, intent) = self.gate_question(run)?;
        let look = &self.look;
        let theme = &look.theme;
        let action = intent.action().map_or_else(
            || intent.key().to_owned(),
            |action| tr(action.label()).to_owned(),
        );
        let (yes, no) = (run.to_owned(), run.to_owned());
        Some(
            div()
                .debug_selector(|| "gate-question".into())
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(px(crate::config::corners::small()))
                .bg(rgb(look.wash(YELLOW)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(look.small())
                        .text_color(rgb(theme.foreground))
                        .child(trf("{} asks to: {}", &[&tr(kind.label()), &action])),
                )
                .child(
                    look.button("gate-confirm", tr("Confirm"), true)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.answer_gate(&yes, true, cx);
                        })),
                )
                .child(
                    look.button("gate-decline", tr("Decline"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.answer_gate(&no, false, cx);
                        })),
                ),
        )
    }

    fn render_gate_setup(&self, cx: &mut Context<Self>) -> Option<Div> {
        let commands = self.quality.setup.as_ref()?;
        let look = &self.look;
        let theme = &look.theme;
        Some(
            div()
                .debug_selector(|| "gate-setup".into())
                .flex()
                .flex_col()
                .gap_1()
                .px_3()
                .py_2()
                .rounded(px(crate::config::corners::small()))
                .border_1()
                .border_color(rgb(theme.active))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(look.small())
                                .text_color(rgb(theme.foreground))
                                .child(tr(
                                    "Set up e2e in this repository first. Run these commands in its checkout and commit the result; OFA never installs packages itself.",
                                )),
                        )
                        .child(
                            look.icon_button("gate-setup-close", "icons/close.svg")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.quality.setup = None;
                                    this.quality.setup_dismissed = true;
                                    cx.notify();
                                })),
                        ),
                )
                .children(commands.iter().map(|command| {
                    look.mono(command.clone())
                        .text_color(rgb(theme.subtext()))
                })),
        )
    }
}
