//! A Linear issue's actions in the detail panel: moving it to a state, asking
//! Claude about it, and making a new issue in its team; and a search of the
//! team from the list. Each change asks first, and every call to Linear or to
//! Claude runs on the service's worker or a thread of its own, never on this
//! thread.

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

/// What the dialog is for. A new issue and an edit share the title and
/// description fields; a comment uses the description field as its text.
pub(crate) enum FormKind {
    New,
    Edit { id: String, identifier: String },
    Comment { id: String, identifier: String },
}

/// The dialog over a Linear issue: new, edit, or comment.
pub(crate) struct Create {
    source: SourceKey,
    kind: FormKind,
    title: Entity<SearchInput>,
    description: Entity<SearchInput>,
    priority: Entity<SearchInput>,
    /// The request a new issue is drafted from; only for a new issue.
    request: Option<Entity<SearchInput>>,
    problem: Option<&'static str>,
}

impl OrchestratorView {
    /// The Linear team the list shows, if any: where a search looks.
    pub(super) fn linear_source(&self) -> Option<SourceKey> {
        self.snapshot
            .sources
            .iter()
            .find(|status| status.key.provider == Provider::Linear)
            .map(|status| status.key.clone())
    }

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
                .debug_selector(move || id.into())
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
        // Known only once the service has tried `claude`; until then the
        // buttons work, and a missing `claude` is reported by the answer.
        let claude_ready = self.snapshot.claude_available != Some(false);
        let (foreground, surface) = (look.theme.foreground, look.theme.surface);
        let claude = |id: &'static str, label: &'static str, ask: LinearAsk| {
            let key = item.key.canonical();
            let button = look
                .button(id, tr(label), false)
                .debug_selector(move || id.into());
            if claude_ready {
                button.on_click(cx.listener(move |this, _, _, cx| this.ask_linear(ask, &key, cx)))
            } else {
                button.opacity(0.5).tooltip(move |_, cx| {
                    cx.new(|_| crate::usage::Hint {
                        text: tr("Claude Code is not installed or not signed in").into(),
                        foreground,
                        surface,
                    })
                    .into()
                })
            }
        };
        let (source, id, identifier) = (
            item.key.source.clone(),
            item.key.native_id.clone(),
            item.identifier.clone(),
        );
        let edit = {
            let (source, id, identifier) = (source.clone(), id.clone(), identifier.clone());
            let (title, description) = (item.title.clone(), item.description.clone());
            look.button("orchestrator-linear-edit", tr("Edit\u{2026}"), false)
                .debug_selector(|| "orchestrator-linear-edit".into())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_linear_form(
                        source.clone(),
                        FormKind::Edit {
                            id: id.clone(),
                            identifier: identifier.clone(),
                        },
                        (title.clone(), description.clone().unwrap_or_default()),
                        window,
                        cx,
                    );
                }))
        };
        let comment = {
            let (source, id, identifier) = (source.clone(), id.clone(), identifier.clone());
            look.button("orchestrator-linear-comment", tr("Comment\u{2026}"), false)
                .debug_selector(|| "orchestrator-linear-comment".into())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_linear_form(
                        source.clone(),
                        FormKind::Comment {
                            id: id.clone(),
                            identifier: identifier.clone(),
                        },
                        (String::new(), String::new()),
                        window,
                        cx,
                    );
                }))
        };
        // Only an issue an agent has worked on has a result to post.
        let report = self.latest_run_of(&item.key.canonical()).map(|run| {
            let (source, id, identifier) = (source.clone(), id.clone(), identifier.clone());
            let draft = super::run_report::report_text(run);
            look.button(
                "orchestrator-linear-report",
                tr("Post run result\u{2026}"),
                false,
            )
            .debug_selector(|| "orchestrator-linear-report".into())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_linear_form(
                    source.clone(),
                    FormKind::Comment {
                        id: id.clone(),
                        identifier: identifier.clone(),
                    },
                    (String::new(), draft.clone()),
                    window,
                    cx,
                );
            }))
        });
        let archive = {
            let (id, identifier) = (id.clone(), identifier.clone());
            look.button("orchestrator-linear-archive", tr("Archive"), false)
                .debug_selector(|| "orchestrator-linear-archive".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ask(
                        Confirm::LinearArchive {
                            id: id.clone(),
                            identifier: identifier.clone(),
                        },
                        cx,
                    );
                }))
        };
        let create = look
            .button("orchestrator-linear-new", tr("New issue\u{2026}"), false)
            .debug_selector(|| "orchestrator-linear-new".into())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_linear_create(source.clone(), window, cx);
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
                        .child(claude(
                            "orchestrator-linear-analyze",
                            "Analyze",
                            LinearAsk::Analyze,
                        ))
                        .child(claude(
                            "orchestrator-linear-draft-comment",
                            "Draft comment",
                            LinearAsk::DraftComment,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(create)
                        .child(edit)
                        .child(comment)
                        .children(report)
                        .child(archive),
                )
                .children(self.linear_answer(item, cx)),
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
            self.linear_waiting = Some((seq, key.to_owned()));
        } else {
            self.report(crate::orchestrator::Error::Busy, cx);
        }
        cx.notify();
    }

    /// "Asking Claude" while it answers about `item`, then what it answered.
    fn linear_answer(&self, item: &Item, cx: &mut Context<Self>) -> Option<Div> {
        let look = &self.look;
        let theme = &look.theme;
        let key = item.key.canonical();
        let newest = self.snapshot.linear_ai.as_ref();
        let waiting = self.linear_waiting.as_ref().is_some_and(|(seq, asked)| {
            *asked == key && newest.is_none_or(|answer| answer.seq < *seq)
        });
        if waiting {
            return Some(
                div()
                    .text_color(rgb(theme.subtext()))
                    .child(tr("Asking Claude\u{2026}")),
            );
        }
        let answer = newest.filter(|answer| answer.item == key)?;
        let body = match answer.result.as_ref() {
            Ok(LinearReply::Brief(text) | LinearReply::Analysis(text)) => div().child(text.clone()),
            // A draft answers the form, not an issue's panel.
            Ok(LinearReply::IssueDraft(_)) => return None,
            Ok(LinearReply::CommentDraft(text)) => {
                let (source, id, identifier) = (
                    item.key.source.clone(),
                    item.key.native_id.clone(),
                    item.identifier.clone(),
                );
                let draft = text.clone();
                div().flex().flex_col().gap_2().child(text.clone()).child(
                    look.button(
                        "orchestrator-linear-draft-use",
                        tr("Edit and post\u{2026}"),
                        false,
                    )
                    .debug_selector(|| "orchestrator-linear-draft-use".into())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_linear_form(
                            source.clone(),
                            FormKind::Comment {
                                id: id.clone(),
                                identifier: identifier.clone(),
                            },
                            (String::new(), draft.clone()),
                            window,
                            cx,
                        );
                    })),
                )
            }
            Ok(LinearReply::Related(items) | LinearReply::Found(items)) if items.is_empty() => {
                div().child(tr("No related issues found."))
            }
            Ok(LinearReply::Related(items) | LinearReply::Found(items)) => div()
                .flex()
                .flex_col()
                .gap_1()
                .children(items.iter().map(|related| {
                    div().child(format!("{}  {}", related.identifier, related.title))
                })),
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
                .rounded(px(crate::config::corners::control()))
                .bg(rgb(theme.surface))
                .text_size(look.small())
                .child(body),
        )
    }

    /// Searches the Linear team for what the filter box holds, closed issues
    /// too, and opens the results.
    pub(super) fn search_linear(&mut self, source: SourceKey, cx: &mut Context<Self>) {
        let text = self.query.trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.linear_seq += 1;
        let seq = self.linear_seq;
        let sent = self
            .service
            .as_ref()
            .is_some_and(|service| service.linear_search(seq, source, text));
        if sent {
            self.linear_search = Some(seq);
        } else {
            self.report(crate::orchestrator::Error::Busy, cx);
        }
        cx.notify();
    }

    /// The results of a Linear search, or a note that it is still running.
    pub(super) fn render_linear_search(&self, seq: u64, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let answer = self
            .snapshot
            .linear_ai
            .as_ref()
            .filter(|answer| answer.item.is_empty() && answer.seq >= seq);
        let body = match answer.map(|answer| answer.result.as_ref()) {
            None => div().child(tr("Searching\u{2026}")),
            Some(Ok(LinearReply::Found(items))) if items.is_empty() => {
                div().child(tr("No issues found."))
            }
            Some(Ok(LinearReply::Found(items))) => {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(items.iter().map(|found| {
                        div().child(format!(
                            "{}  {}  ({})",
                            found.identifier, found.title, found.state
                        ))
                    }))
            }
            Some(Ok(_)) => div(),
            Some(Err(error)) => div()
                .text_color(rgb(look.hue(super::look::RED)))
                .child(error.to_string()),
        };
        card(look)
            .w_full()
            .max_w(px(460.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Linear search")),
            )
            .child(body.text_size(look.small()))
            .child(
                div().flex().child(div().flex_1()).child(
                    look.button("orchestrator-linear-search-close", tr("Close"), false)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_overlays(window, cx);
                        })),
                ),
            )
            .into_any_element()
    }

    /// Opens the new-issue dialog for the team `source` names.
    pub(super) fn open_linear_create(
        &mut self,
        source: SourceKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_linear_form(
            source,
            FormKind::New,
            (String::new(), String::new()),
            window,
            cx,
        );
    }

    /// Opens the dialog for `kind`, with `prefill` as the title and
    /// description an edit starts from.
    pub(super) fn open_linear_form(
        &mut self,
        source: SourceKey,
        kind: FormKind,
        prefill: (String, String),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let look = &self.look;
        let field = |placeholder: &'static str, text: &str, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = SearchInput::new(cx);
                input.set_placeholder(tr(placeholder), cx);
                input.set_appearance(look.ui.clone(), look.theme.clone(), cx);
                if !text.is_empty() {
                    input.set_text_selected(text, cx);
                }
                input
            })
        };
        let title = field("Title", &prefill.0, cx);
        let description = field(
            match kind {
                FormKind::Comment { .. } => "Write a comment",
                _ => "Description (optional)",
            },
            &prefill.1,
            cx,
        );
        let priority = field("Priority 0-4 (optional)", "", cx);
        let request = matches!(kind, FormKind::New)
            .then(|| field("Describe the issue for Claude to draft", "", cx));
        let first = match kind {
            FormKind::Comment { .. } => &description,
            _ => &title,
        };
        let focus = first.read(cx).focus.clone();
        window.focus(&focus, cx);
        self.linear_create = Some(Create {
            source,
            kind,
            title,
            description,
            priority,
            request,
            problem: None,
        });
        cx.notify();
    }

    /// Sends what the dialog holds, as its button confirms it.
    pub(super) fn submit_linear_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(create) = &mut self.linear_create else {
            return;
        };
        let title = create.title.read(cx).text().trim().to_owned();
        let description = create.description.read(cx).text().trim().to_owned();
        let action = match &create.kind {
            FormKind::New => {
                if title.is_empty() {
                    create.problem = Some(crate::i18n::trk("A title is required."));
                    cx.notify();
                    return;
                }
                Action::LinearCreate {
                    source: create.source.clone(),
                    title,
                    description: (!description.is_empty()).then_some(description),
                }
            }
            FormKind::Edit { id, .. } => {
                if title.is_empty() {
                    create.problem = Some(crate::i18n::trk("A title is required."));
                    cx.notify();
                    return;
                }
                let priority = create.priority.read(cx).text().trim().to_owned();
                let priority = match priority.as_str() {
                    "" => None,
                    text => match text.parse::<u8>() {
                        Ok(level) if level <= 4 => Some(level),
                        _ => {
                            create.problem = Some(crate::i18n::trk("Priority is 0 to 4."));
                            cx.notify();
                            return;
                        }
                    },
                };
                Action::LinearEdit {
                    id: id.clone(),
                    edit: crate::orchestrator::linear::IssueEdit {
                        title: Some(title),
                        description: Some(description),
                        priority,
                    },
                }
            }
            FormKind::Comment { id, .. } => {
                if description.is_empty() {
                    create.problem = Some(crate::i18n::trk("A comment is required."));
                    cx.notify();
                    return;
                }
                Action::LinearComment {
                    id: id.clone(),
                    text: description,
                }
            }
        };
        self.act(action, cx);
        self.close_overlays(window, cx);
    }

    /// Asks Claude to draft the new issue from the request field, after the
    /// user agreed once for this run of the app.
    pub(super) fn request_draft(&mut self, cx: &mut Context<Self>) {
        let Some(create) = &self.linear_create else {
            return;
        };
        let Some(request) = create.request.as_ref() else {
            return;
        };
        let text = request.read(cx).text().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let team = create.source.repository.clone();
        if crate::orchestrator::linear::Consent::session().granted() {
            self.send_draft(team, text, cx);
        } else {
            self.ask(
                Confirm::LinearDraft {
                    team,
                    request: text,
                },
                cx,
            );
        }
    }

    /// Sends the request to the service; the draft arrives in the snapshot.
    pub(super) fn send_draft(&mut self, team: String, request: String, cx: &mut Context<Self>) {
        self.linear_seq += 1;
        let seq = self.linear_seq;
        let sent = self
            .service
            .as_ref()
            .is_some_and(|service| service.linear_draft(seq, team, request));
        if sent {
            self.linear_draft = Some(seq);
        } else {
            self.report(crate::orchestrator::Error::Busy, cx);
        }
        cx.notify();
    }

    /// Fills the new-issue form with a draft, which the user then reviews
    /// before the Create button sends it.
    pub(super) fn use_draft(
        &mut self,
        draft: &crate::orchestrator::linear::IssueDraft,
        cx: &mut Context<Self>,
    ) {
        let Some(create) = &mut self.linear_create else {
            return;
        };
        create
            .title
            .update(cx, |input, cx| input.set_text_selected(&draft.title, cx));
        create.description.update(cx, |input, cx| {
            input.set_text_selected(&draft.description, cx)
        });
        create.problem = None;
        cx.notify();
    }

    /// The draft area of the new-issue form: the request field, its button,
    /// and what Claude drafted once it answers.
    fn draft_area(&self, create: &Create, cx: &mut Context<Self>) -> Option<Div> {
        let request = create.request.clone()?;
        let look = &self.look;
        let waiting = self.linear_draft;
        let answer = self
            .snapshot
            .linear_ai
            .as_ref()
            .filter(|answer| answer.item == crate::orchestrator::DRAFT_ITEM);
        let status = match (waiting, answer) {
            (Some(seq), Some(answer)) if answer.seq >= seq => match answer.result.as_ref() {
                Ok(LinearReply::IssueDraft(draft)) => {
                    let use_it = draft.clone();
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(draft.title.clone()),
                        )
                        .child(div().child(draft.description.clone()))
                        .child(
                            look.button("orchestrator-linear-draft-use", tr("Use draft"), false)
                                .debug_selector(|| "orchestrator-linear-draft-use".into())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.use_draft(&use_it, cx);
                                })),
                        )
                        .into_any_element()
                }
                Ok(_) => div().child(tr("No draft.")).into_any_element(),
                Err(error) => div()
                    .text_color(rgb(look.hue(super::look::RED)))
                    .child(error.to_string())
                    .into_any_element(),
            },
            (Some(_), _) => div().child(tr("Drafting\u{2026}")).into_any_element(),
            (None, _) => div().into_any_element(),
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .px_2()
                        .py(px(4.))
                        .rounded(px(crate::config::corners::control()))
                        .bg(rgb(look.theme.background))
                        .border_1()
                        .border_color(rgb(look.theme.active))
                        .child(request),
                )
                .child(
                    div().flex().justify_end().child(
                        look.button("orchestrator-linear-draft-ai", tr("Draft with AI"), false)
                            .debug_selector(|| "orchestrator-linear-draft-ai".into())
                            .on_click(cx.listener(|this, _, _, cx| this.request_draft(cx))),
                    ),
                )
                .child(status),
        )
    }

    /// The dialog over a Linear issue: new, edit, or comment.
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
                .rounded(px(crate::config::corners::control()))
                .bg(rgb(theme.background))
                .border_1()
                .border_color(rgb(theme.active))
                .child(input.clone())
        };
        let (heading, submit) = match &create.kind {
            FormKind::New => (
                trf("New issue in {}", &[&create.source.repository]),
                tr("Create"),
            ),
            FormKind::Edit { identifier, .. } => (trf("Edit {}", &[identifier]), tr("Save")),
            FormKind::Comment { identifier, .. } => {
                (trf("Comment on {}", &[identifier]), tr("Comment"))
            }
        };
        let comment = matches!(create.kind, FormKind::Comment { .. });
        let edit = matches!(create.kind, FormKind::Edit { .. });
        card(look)
            .w_full()
            .max_w(px(420.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(heading))
            .children(self.draft_area(create, cx))
            .when(!comment, |card| card.child(field(&create.title)))
            .child(field(&create.description))
            .when(edit, |card| card.child(field(&create.priority)))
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
                            .debug_selector(|| "orchestrator-linear-create-cancel".into())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_overlays(window, cx);
                            })),
                    )
                    .child(
                        look.button("orchestrator-linear-create-submit", submit, true)
                            .debug_selector(|| "orchestrator-linear-create-submit".into())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_linear_create(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }
}
