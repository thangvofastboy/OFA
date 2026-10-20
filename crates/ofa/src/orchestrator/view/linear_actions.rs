//! A Linear issue's actions in the detail panel: moving it to a state, asking
//! Claude about it, and making a new issue in its team. Each change asks
//! first, and every call to Linear or to Claude runs on the service's worker
//! or a thread of its own, never on this thread.

use super::{
    OrchestratorView,
    dispatch::{Confirm, card},
};
use crate::{
    i18n::{tr, trf},
    orchestrator::{
        Action, Item, LinearAsk, LinearReply, Provider, SourceKey, actions::LinearKind,
    },
    search_input::SearchInput,
};
use gpui::{prelude::*, *};

/// The new-issue dialog's fields.
pub(crate) struct Create {
    source: SourceKey,
    title: Entity<SearchInput>,
    description: Entity<SearchInput>,
    problem: Option<&'static str>,
}

impl OrchestratorView {
    /// The buttons for a Linear issue, and Claude's answer about it; nothing
    /// for any other item.
    pub(super) fn linear_controls(&self, item: &Item, cx: &mut Context<Self>) -> Option<Div> {
        if item.key.source.provider != Provider::Linear {
            return None;
        }
        let look = &self.look;
        let state = |id: &'static str, label: &'static str, kind: LinearKind| {
            let (source, issue, identifier) = (
                item.key.source.clone(),
                item.key.native_id.clone(),
                item.identifier.clone(),
            );
            look.button(id, tr(label), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ask(
                        Confirm::LinearState {
                            source: source.clone(),
                            id: issue.clone(),
                            identifier: identifier.clone(),
                            kind,
                        },
                        cx,
                    );
                }))
        };
        let claude = |id: &'static str, label: &'static str, ask: LinearAsk| {
            let key = item.key.canonical();
            look.button(id, tr(label), false)
                .on_click(cx.listener(move |this, _, _, cx| this.ask_linear(ask, &key, cx)))
        };
        let source = item.key.source.clone();
        let create = look
            .button("orchestrator-linear-new", tr("New issue\u{2026}"), false)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_linear_create(source.clone(), cx);
            }));
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pt_4()
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(state(
                            "orchestrator-linear-started",
                            "In progress",
                            LinearKind::Started,
                        ))
                        .child(state(
                            "orchestrator-linear-done",
                            "Done",
                            LinearKind::Completed,
                        ))
                        .child(state(
                            "orchestrator-linear-canceled",
                            "Canceled",
                            LinearKind::Canceled,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(claude(
                            "orchestrator-linear-related",
                            "Find related",
                            LinearAsk::Related,
                        ))
                        .child(claude(
                            "orchestrator-linear-brief",
                            "Summarize",
                            LinearAsk::Brief,
                        ))
                        .child(create),
                )
                .children(self.linear_answer(item)),
        )
    }

    /// Asks Claude about the issue `key`, after the user agreed once for this
    /// run of the app that its text may be sent.
    pub(super) fn ask_linear(&mut self, ask: LinearAsk, key: &str, cx: &mut Context<Self>) {
        if crate::orchestrator::linear::Consent::session().granted() {
            self.request_linear(ask, key, cx);
        } else {
            self.ask(
                Confirm::LinearAi {
                    ask,
                    item: key.to_owned(),
                },
                cx,
            );
        }
    }

    /// Sends the question to the service; its answer arrives in the snapshot.
    pub(super) fn request_linear(&mut self, ask: LinearAsk, key: &str, cx: &mut Context<Self>) {
        let Some(item) = self.item(key).cloned() else {
            return;
        };
        self.linear_seq += 1;
        let seq = self.linear_seq;
        let sent = self
            .service
            .as_ref()
            .is_some_and(|service| service.linear_ai(seq, ask, item));
        if sent {
            self.linear_waiting = Some(seq);
        } else {
            self.report(crate::orchestrator::Error::Busy, cx);
        }
        cx.notify();
    }

    /// "Asking Claude" while it answers, then what it answered about `item`.
    fn linear_answer(&self, item: &Item) -> Option<Div> {
        let look = &self.look;
        let theme = &look.theme;
        let answer = self
            .snapshot
            .linear_ai
            .as_ref()
            .filter(|answer| answer.item == item.key.canonical());
        let waiting = self.linear_waiting.is_some_and(|seq| {
            self.snapshot
                .linear_ai
                .as_ref()
                .is_none_or(|answer| answer.seq < seq)
        });
        if waiting {
            return Some(
                div()
                    .text_color(rgb(theme.subtext()))
                    .child(tr("Asking Claude\u{2026}")),
            );
        }
        let answer = answer?;
        let body = match answer.result.as_ref() {
            Ok(LinearReply::Brief(text)) => div().child(text.clone()),
            Ok(LinearReply::Related(items)) if items.is_empty() => {
                div().child(tr("No related issues found."))
            }
            Ok(LinearReply::Related(items)) => {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(items.iter().map(|related| {
                        div().child(format!("{}  {}", related.identifier, related.title))
                    }))
            }
            Err(error) => div()
                .text_color(rgb(look.hue(super::look::RED)))
                .child(error.to_string()),
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded(px(crate::config::corners::CONTROL))
                .bg(rgb(theme.surface))
                .text_size(look.small())
                .child(body),
        )
    }

    /// Opens the new-issue dialog for the team `source` names.
    pub(super) fn open_linear_create(&mut self, source: SourceKey, cx: &mut Context<Self>) {
        let look = &self.look;
        let field = |placeholder: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = SearchInput::new(cx);
                input.set_placeholder(tr(placeholder), cx);
                input.set_appearance(look.ui.clone(), look.theme.clone(), cx);
                input
            })
        };
        let title = field("Title", cx);
        let description = field("Description (optional)", cx);
        self.linear_create = Some(Create {
            source,
            title,
            description,
            problem: None,
        });
        cx.notify();
    }

    /// Makes the issue, as the Create button confirms it.
    fn submit_linear_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(create) = &mut self.linear_create else {
            return;
        };
        let title = create.title.read(cx).text().trim().to_owned();
        if title.is_empty() {
            create.problem = Some(trk_title_required());
            cx.notify();
            return;
        }
        let description = create.description.read(cx).text().trim().to_owned();
        let action = Action::LinearCreate {
            source: create.source.clone(),
            title,
            description: (!description.is_empty()).then_some(description),
        };
        self.act(action, cx);
        self.close_overlays(window, cx);
    }

    /// The new-issue dialog.
    pub(super) fn render_linear_create(
        &self,
        create: &Create,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let field = |input: &Entity<SearchInput>| {
            div()
                .px_2()
                .py(px(4.))
                .rounded(px(crate::config::corners::CONTROL))
                .bg(rgb(theme.background))
                .border_1()
                .border_color(rgb(theme.active))
                .child(input.clone())
        };
        card(look)
            .w(px(420.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(trf("New issue in {}", &[&create.source.repository])),
            )
            .child(field(&create.title))
            .child(field(&create.description))
            .children(create.problem.map(|problem| {
                div()
                    .text_size(look.small())
                    .text_color(rgb(look.hue(super::look::RED)))
                    .child(tr(problem))
            }))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        look.button("orchestrator-linear-create-cancel", tr("Cancel"), false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_overlays(window, cx);
                            })),
                    )
                    .child(
                        look.button("orchestrator-linear-create-submit", tr("Create"), true)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_linear_create(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }
}

/// Shown when Create is pressed with no title.
fn trk_title_required() -> &'static str {
    crate::i18n::trk("A title is required.")
}
