//! Starting an agent on an item, and the run actions that change things:
//! the dispatch dialog, the confirmations for stopping an agent, removing a
//! worktree, or deleting a bead, and the banner with each action's outcome.

use super::{OrchestratorView, look::agent_icon};
use crate::{
    config::{corners, mix},
    i18n::{tr, trf, trk},
    orchestrator::{
        Action, DispatchRequest, Item, LinearAsk, SourceKey,
        actions::{LinearKind, valid_model},
        prompt::{self, MAX_EXTRA},
    },
    pull_request::MergeMethod,
    search_input::SearchInput,
    teleport::AgentKind,
};
use gpui::{prelude::*, *};

mod persona;
mod routine;
#[cfg(test)]
mod tests;

pub(super) use routine::Waiting;

/// The dispatch dialog's choices.
pub(crate) struct Dialog {
    item: String,
    /// The prompt profile, by index into the snapshot's; `None` is built-in.
    profile: Option<usize>,
    /// A bundled persona's id, whose role goes ahead of the prompt.
    persona: Option<&'static str>,
    /// Whether the prompt names the item's parent and blockers.
    context: bool,
    kind: Option<AgentKind>,
    branch: Entity<SearchInput>,
    extra: Entity<SearchInput>,
    /// The model the agent is started with; its own default when empty.
    model: Entity<SearchInput>,
    /// Another host to start on, by endpoint; the tab's own when `None`.
    pub(super) host: Option<String>,
    problem: Option<&'static str>,
    /// A read-only review of a pull request rather than work on an issue.
    review: bool,
    /// The scheduled routine the dialog was filled from.
    routine: Option<routine::Applied>,
}

/// A destructive action waiting for the user to confirm it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Confirm {
    Stop {
        run: String,
        agent: String,
    },
    Remove {
        run: String,
        branch: String,
    },
    DeleteBead {
        source: SourceKey,
        id: String,
    },
    /// Forgetting a run's record; its worktree and Herdr pane stay.
    Forget {
        run: String,
    },
    /// Moving a Linear issue to a state of `kind`; `identifier` names it for
    /// the user, `id` is what Linear is asked with.
    LinearState {
        source: SourceKey,
        id: String,
        identifier: String,
        kind: LinearKind,
    },
    /// Archiving a Linear issue, which Linear can restore.
    LinearArchive {
        id: String,
        identifier: String,
    },
    /// Sending the request a new Linear issue is drafted from to Claude Code.
    LinearDraft {
        team: String,
        request: String,
    },
    /// Sending a Linear issue's text to Claude Code, asked once per run of
    /// the app; `item` is the issue's canonical key.
    LinearAi {
        ask: LinearAsk,
        item: String,
    },
    /// Merging the pull request and head commit shown when it was asked.
    Merge {
        method: MergeMethod,
        target: crate::pr_actions::Target,
    },
}

impl Confirm {
    fn text(&self) -> (String, String, &'static str) {
        match self {
            Self::Stop { agent, .. } => (
                trf("Stop {}?", &[agent]),
                tr("Sends Esc, then Ctrl-C to the agent. The worktree is kept.").into(),
                trk("Stop"),
            ),
            Self::Remove { branch, .. } if branch.is_empty() => (
                tr("Remove run?").into(),
                tr("Forgets this failed run. It has no worktree to remove.").into(),
                trk("Remove"),
            ),
            Self::Remove { branch, .. } => (
                tr("Remove worktree?").into(),
                trf(
                    "Removes the checkout of {}, discarding uncommitted changes. Committed work stays on the branch.",
                    &[branch],
                ),
                trk("Remove"),
            ),
            Self::Merge { method, target } => (
                format!("{} #{}?", tr(method.action()), target.number),
                trf(
                    "Merges pull request #{} at head commit {}; GitHub refuses if the branch moved since.",
                    &[
                        &target.number,
                        &target.head().get(..12).unwrap_or(target.head()),
                    ],
                ),
                trk("Merge"),
            ),
            Self::LinearState {
                identifier, kind, ..
            } => (
                trf(
                    "Move {} to {}?",
                    &[
                        identifier,
                        &tr(match kind {
                            LinearKind::Started => "In progress",
                            LinearKind::Completed => "Done",
                            LinearKind::Canceled => "Canceled",
                        }),
                    ],
                ),
                tr("Changes this issue on Linear. Nothing else is touched.").into(),
                trk("Move"),
            ),
            Self::LinearArchive { identifier, .. } => (
                trf("Archive {}?", &[identifier]),
                tr("Archives this issue on Linear. It leaves the open list, and you can restore it on Linear.")
                    .into(),
                trk("Archive"),
            ),
            Self::LinearDraft { .. } => (
                tr("Send this request to Claude Code?").into(),
                tr("The request text goes to the Claude Code session on this machine, to draft an issue. You are asked once until OFA quits.")
                    .into(),
                trk("Send"),
            ),
            Self::LinearAi { .. } => (
                tr("Send this issue to Claude Code?").into(),
                tr("Its title and description, and the titles of other issues in the team, go to the Claude Code session on this machine. You are asked once until OFA quits.")
                    .into(),
                trk("Send"),
            ),
            Self::Forget { .. } => (
                tr("Forget this run?").into(),
                tr("Removes the run from OFA with its events. Its worktree and Herdr pane are kept.")
                    .into(),
                trk("Forget"),
            ),
            Self::DeleteBead { id, .. } => (
                trf("Delete {} permanently?", &[id]),
                tr("Runs bd delete --force. This cannot be undone and removes it for everyone using this .beads.")
                    .into(),
                trk("Delete"),
            ),
        }
    }

    /// The worker action it confirms; a merge goes through `pr_actions`.
    fn action(self) -> Option<Action> {
        match self {
            Self::Stop { run, .. } => Some(Action::Stop { run }),
            Self::Remove { run, .. } => Some(Action::Remove { run }),
            Self::Forget { run } => Some(Action::Forget { run }),
            Self::DeleteBead { source, id } => Some(Action::DeleteBead { source, id }),
            Self::LinearState {
                source, id, kind, ..
            } => Some(Action::LinearState { source, id, kind }),
            Self::LinearArchive { id, .. } => Some(Action::LinearArchive { id }),
            Self::LinearAi { .. } | Self::LinearDraft { .. } | Self::Merge { .. } => None,
        }
    }
}

impl OrchestratorView {
    pub(crate) fn load_agents(
        &mut self,
        endpoint: Option<String>,
        target: herdr_client::ConnectTarget,
        cx: &mut Context<Self>,
    ) {
        if !self
            .service
            .as_ref()
            .is_some_and(|service| service.load_agents(endpoint, target))
        {
            self.report(crate::orchestrator::Error::Busy, cx);
        }
    }

    pub(super) fn select_agent_host(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.dialog {
            dialog.kind = None;
            self.snapshot.installed = None;
            self.snapshot.installed_error = None;
            cx.emit(super::Event::LoadAgents {
                endpoint: dialog.host.clone(),
            });
        }
    }

    pub(super) fn reconcile_agents(&mut self) {
        if let Some(dialog) = &mut self.dialog
            && dialog.host == self.snapshot.installed_endpoint
            && let Some(installed) = &self.snapshot.installed
            && !dialog.kind.is_some_and(|kind| installed.contains(&kind))
        {
            dialog.kind = installed.first().copied();
        }
    }

    /// Opens the dispatch dialog for the item with canonical key `item`.
    pub(super) fn open_dispatch(
        &mut self,
        item: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_dialog(item, false, window, cx);
    }

    /// Opens the dialog for a read-only review of the pull request `item`.
    pub(super) fn open_review(
        &mut self,
        item: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_dialog(item, true, window, cx);
    }

    fn open_dialog(
        &mut self,
        item: String,
        review: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.item(&item).is_none() {
            return;
        }
        self.reload_lessons(cx);
        let Some(found) = self.item(&item) else {
            return;
        };
        if !found.key.source.provider.can_dispatch() {
            self.notice = Some(super::Notice {
                outcome: Err(std::sync::Arc::new(
                    crate::orchestrator::Error::ReadOnlySource {
                        provider: super::inbox::provider_name(found.key.source.provider),
                    },
                )),
            });
            cx.notify();
            return;
        }
        let branch_name = match (&found.pull_request, review) {
            (Some(_), true) => crate::orchestrator::naming::review_branch(found),
            _ => crate::orchestrator::naming::branch(found),
        };
        let field = |placeholder: &str, text: &str, cx: &mut Context<Self>| {
            let (ui, theme) = (self.look.ui.clone(), self.look.theme.clone());
            cx.new(|cx| {
                let mut input = SearchInput::new(cx);
                input.set_placeholder(placeholder, cx);
                input.set_appearance(ui, theme, cx);
                if !text.is_empty() {
                    input.set_text_selected(text, cx);
                }
                input
            })
        };
        let branch = field(tr("Branch name"), &branch_name, cx);
        let extra = field(
            tr("Extra instructions, appended verbatim (optional)"),
            "",
            cx,
        );
        let model = field(tr("Agent default"), "", cx);
        let kind = self
            .snapshot
            .installed
            .as_ref()
            .and_then(|installed| installed.first().copied());
        let focus = extra.read(cx).focus.clone();
        self.dialog = Some(Dialog {
            item,
            profile: None,
            persona: None,
            context: true,
            kind,
            branch,
            extra,
            model,
            host: None,
            problem: None,
            review,
            routine: None,
        });
        self.select_agent_host(cx);
        self.apply_routine(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Starts the open dialog from an earlier attempt: `note` as its extra
    /// instructions, and a branch name no other branch has.
    pub(super) fn prefill_dialog(&mut self, note: &str, cx: &mut Context<Self>) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let branch =
            super::retry::fresh_branch(dialog.branch.read(cx).text(), &self.snapshot.branches);
        dialog
            .branch
            .update(cx, |input, cx| input.set_text_selected(&branch, cx));
        if !note.is_empty() {
            dialog
                .extra
                .update(cx, |input, cx| input.set_text_selected(note, cx));
        }
    }

    /// The open dialog's branch name and extra instructions.
    #[cfg(test)]
    pub(super) fn dialog_texts(&self, cx: &App) -> Option<(String, String)> {
        let dialog = self.dialog.as_ref()?;
        Some((
            dialog.branch.read(cx).text().to_owned(),
            dialog.extra.read(cx).text().to_owned(),
        ))
    }

    pub(super) fn close_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let open = self.dialog.take().is_some()
            | self.confirm.take().is_some()
            | self.linear_create.take().is_some()
            | self.linear_search.take().is_some();
        if open {
            window.focus(&self.focus, cx);
            cx.notify();
        }
        open
    }

    fn submit_dispatch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let Some(kind) = dialog.kind.filter(|kind| {
            dialog.host == self.snapshot.installed_endpoint
                && self
                    .snapshot
                    .installed
                    .as_ref()
                    .is_some_and(|agents| agents.contains(kind))
        }) else {
            dialog.problem = Some(tr("Pick an agent installed on this host."));
            cx.notify();
            return;
        };
        let branch = dialog.branch.read(cx).text().trim().to_owned();
        if !prompt::valid_branch(&branch) {
            dialog.problem = Some(tr("That branch name is not one Git accepts."));
            cx.notify();
            return;
        }
        let extra = dialog.extra.read(cx).text().to_owned();
        if extra.len() > MAX_EXTRA {
            dialog.problem = Some(tr("Extra instructions are limited to 16 KiB."));
            cx.notify();
            return;
        }
        let model = dialog.model.read(cx).text().trim().to_owned();
        if !model.is_empty() && !valid_model(&model) {
            dialog.problem = Some(tr(
                "A model name has no spaces and does not start with a dash.",
            ));
            cx.notify();
            return;
        }
        let host = dialog.host.clone();
        let Some(item) = self
            .snapshot
            .items
            .iter()
            .find(|item| item.key.canonical() == dialog.item)
        else {
            return;
        };
        let profile = dialog
            .profile
            .and_then(|index| self.snapshot.profiles.get(index));
        let remote = self
            .snapshot
            .repo
            .as_ref()
            .and_then(|info| info.remote.as_ref())
            .map(|remote| remote.url.as_str());
        let persona = dialog.persona.and_then(crate::personas::find);
        let text = match (&item.pull_request, dialog.review) {
            (Some(pr), true) => {
                prompt::compose_review_framed(item, pr, remote, profile, &extra, persona)
            }
            _ => {
                let company = crate::company::active(cx);
                let home = crate::config::home().ok();
                let repo = self.snapshot.repo.as_ref();
                let goal = company.goal_for(
                    &crate::company::RepoRef {
                        path: repo.map(|info| std::path::Path::new(info.main_root.as_str())),
                        remote,
                    },
                    home.as_deref(),
                );
                let mut context = prompt::Context::resolve(item, &self.snapshot.items);
                context.repo_goal = goal;
                context.lessons = self.lessons.clone();
                context.earlier_attempts = prompt::earlier_attempts(item, &self.snapshot.runs);
                let framing = prompt::Framing {
                    persona,
                    context: dialog.context.then_some(&context),
                };
                prompt::compose_framed(item, profile, &extra, framing)
            }
        };
        let request = DispatchRequest {
            item_key: dialog.item.clone(),
            config_dir: None,
            effort: None,
            kind,
            model: (!model.is_empty()).then_some(model),
            prompt: text,
            record: (item.key.source.provider == crate::orchestrator::Provider::Linear)
                .then(|| Box::new(item.clone())),
            branch,
            workspace_id: self.request.workspace_id.clone(),
            base: None,
            elsewhere: None,
            member: None,
            persona: dialog.persona.map(str::to_owned),
            routine: dialog
                .routine
                .as_ref()
                .map(|applied| applied.routine().to_owned()),
            tuning: None,
        };
        match host {
            // The window knows the other host and sets the request up for it.
            Some(endpoint) => cx.emit(super::Event::Dispatch {
                request: Box::new(request),
                endpoint,
            }),
            None => self.act(Action::Dispatch(Box::new(request)), cx),
        }
        self.dialog = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Sends the message field's text to the newest run of the open item.
    pub(super) fn send_message(&mut self, cx: &mut Context<Self>) {
        let text = self.message.read(cx).text().trim().to_owned();
        let Some(detail) = &self.detail else {
            return;
        };
        let runs = super::rows::Runs::new(&self.snapshot.runs, &self.snapshot.sessions, &self.live);
        let Some(run) = runs
            .of_item(&detail.key)
            .first()
            .map(|row| runs.runs[row.run].id.clone())
        else {
            return;
        };
        if text.is_empty() {
            return;
        }
        self.act(Action::Send { run, text }, cx);
        self.message.update(cx, |input, cx| input.clear(cx));
    }

    pub(super) fn ask(&mut self, confirm: Confirm, cx: &mut Context<Self>) {
        self.confirm = Some(confirm);
        cx.notify();
    }

    /// The outcome of the newest action, with a dismiss button.
    pub(super) fn render_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = &self.look;
        let notice = self.notice.as_ref()?;
        let (hue, text) = match &notice.outcome {
            Ok(text) => (super::look::GREEN, tr(text).to_owned()),
            Err(error) => (super::look::RED, error.to_string()),
        };
        Some(
            div()
                .id("orchestrator-notice")
                .flex_none()
                .mx_4()
                .mb_2()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(px(corners::CONTROL))
                .bg(rgb(look.wash(hue)))
                .child(look.dot(look.hue(hue), 7.))
                .child(div().flex_1().min_w_0().text_size(look.small()).child(text))
                .child(
                    look.icon_button("orchestrator-notice-close", "icons/close.svg")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.notice = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    /// The dialog or confirmation over the view, if one is open.
    pub(super) fn render_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let card = if let Some(dialog) = &self.dialog {
            self.render_dialog(dialog, cx)
        } else if let Some(confirm) = &self.confirm {
            self.render_confirm(confirm, cx)
        } else if let Some(create) = &self.linear_create {
            self.render_linear_create(create, cx)
        } else if let Some(seq) = self.linear_search {
            self.render_linear_search(seq, cx)
        } else {
            return None;
        };
        let theme = &self.look.theme;
        let backdrop = (mix(theme.background, theme.foreground, 12) << 8) | 0xB0;
        Some(
            div()
                .id("orchestrator-overlay")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(rgba(backdrop))
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                // A short window or large text scrolls the card rather than
                // pushing its fields and buttons out of reach.
                .child(
                    div()
                        .id("orchestrator-overlay-card")
                        .debug_selector(|| "orchestrator-overlay-card".into())
                        .max_h_full()
                        .max_w_full()
                        .overflow_y_scroll()
                        .child(card),
                )
                .into_any_element(),
        )
    }

    fn render_confirm(&self, confirm: &Confirm, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let (title, body, verb) = confirm.text();
        let confirm = confirm.clone();
        card(look)
            .w(px(420.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                div()
                    .text_size(look.small())
                    .text_color(rgb(look.theme.subtext()))
                    .child(body),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        look.button("orchestrator-confirm-cancel", tr("Cancel"), false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_overlays(window, cx);
                            })),
                    )
                    .child(
                        danger(look, verb).on_click(cx.listener(move |this, _, window, cx| {
                            match confirm.clone() {
                                Confirm::Merge { method, target } => {
                                    this.merge(method, &target, cx)
                                }
                                Confirm::LinearDraft { team, request } => {
                                    crate::orchestrator::linear::Consent::grant_session();
                                    this.send_draft(team, request, cx);
                                }
                                Confirm::LinearAi { ask, item } => {
                                    crate::orchestrator::linear::Consent::grant_session();
                                    this.request_linear(ask, &item, cx);
                                }
                                confirm => {
                                    if let Some(action) = confirm.action() {
                                        this.act(action, cx);
                                    }
                                }
                            }
                            this.close_overlays(window, cx);
                        })),
                    ),
            )
            .into_any_element()
    }

    fn render_dialog(&self, dialog: &Dialog, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let item = self
            .snapshot
            .items
            .iter()
            .find(|item| item.key.canonical() == dialog.item);
        let host = match &self.request.target {
            herdr_client::ConnectTarget::Ssh { target, .. } => target.clone(),
            _ => tr("this machine").into(),
        };
        let section = |title: &'static str, body: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(look.label(title))
                .child(body)
        };
        let field = |input: &Entity<SearchInput>| {
            div()
                .px_2()
                .py(px(4.))
                .rounded(px(corners::CONTROL))
                .bg(rgb(theme.background))
                .border_1()
                .border_color(rgb(theme.active))
                .child(input.clone())
        };
        let profiles = std::iter::once((None, "built-in".to_owned())).chain(
            self.snapshot
                .profiles
                .iter()
                .enumerate()
                .map(|(index, profile)| (Some(index), profile.name.clone())),
        );
        let segmented = div()
            .flex()
            .flex_wrap()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(corners::CONTROL))
            .bg(rgb(theme.surface))
            .children(profiles.map(|(index, name)| {
                let on = index == dialog.profile;
                div()
                    .id(SharedString::from(format!("orchestrator-profile-{name}")))
                    .px_3()
                    .py(px(3.))
                    .rounded(px(corners::SMALL))
                    .cursor_pointer()
                    .when(on, |el| el.bg(rgb(theme.background)))
                    .text_size(look.small())
                    .text_color(rgb(if on { theme.foreground } else { theme.muted }))
                    .child(if index.is_none() {
                        tr("built-in").to_owned()
                    } else {
                        name
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(dialog) = &mut this.dialog {
                            dialog.profile = index;
                        }
                        cx.notify();
                    }))
            }));
        let agents: Vec<AgentKind> = self
            .snapshot
            .installed
            .as_ref()
            .filter(|_| dialog.host == self.snapshot.installed_endpoint)
            .map(|installed| installed.iter().copied().take(8).collect())
            .unwrap_or_default();
        let tiles = if agents.is_empty() {
            look.muted(
                if dialog.host == self.snapshot.installed_endpoint
                    && self.snapshot.installed_error.is_some()
                {
                    tr("Could not discover agents. Select the host to retry.")
                } else if self.snapshot.installed.is_none()
                    || dialog.host != self.snapshot.installed_endpoint
                {
                    tr("Looking for installed agents\u{2026}")
                } else {
                    tr("No supported agent is installed on this host.")
                },
            )
            .into_any_element()
        } else {
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(agents.into_iter().map(|kind| {
                    let on = dialog.kind == Some(kind);
                    div()
                        .id(SharedString::from(format!(
                            "orchestrator-agent-{}",
                            kind.name()
                        )))
                        .w(px(84.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .py_2()
                        .rounded(px(corners::CONTROL))
                        .border_1()
                        .border_color(rgb(if on { theme.primary() } else { theme.active }))
                        .when(on, |el| el.bg(rgb(theme.primary_wash())))
                        .cursor_pointer()
                        .child(look.icon(agent_icon(kind.name()), 20., theme.foreground))
                        .child(div().text_size(look.small()).child(kind.name()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(dialog) = &mut this.dialog {
                                dialog.kind = Some(kind);
                            }
                            cx.notify();
                        }))
                }))
                .into_any_element()
        };
        card(look)
            .w(px(600.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(look.ui.size + 3.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if dialog.review {
                                tr("Review with agent")
                            } else {
                                tr("Dispatch agent")
                            }),
                    )
                    .child(look.chip(trf("on {}", &[&host])))
                    .child(
                        look.icon_button("orchestrator-dialog-close", "icons/close.svg")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_overlays(window, cx);
                            })),
                    ),
            )
            .when_some(item, |el, item| el.child(item_line(look, item)))
            .child(section(tr("PROMPT"), segmented.into_any_element()))
            .child(section(tr("PERSONA"), self.render_personas(dialog, cx)))
            .when_some(
                item.filter(|_| !dialog.review)
                    .map(|item| self.render_context_toggle(dialog, item, cx)),
                |el, toggle| el.child(toggle),
            )
            .child(section(tr("AGENT"), tiles))
            .when_some(self.render_hosts(dialog, cx), |el, hosts| {
                el.child(section(tr("HOST"), hosts))
            })
            .child(section(
                tr("MODEL"),
                field(&dialog.model).into_any_element(),
            ))
            .child(section(
                tr("BRANCH"),
                field(&dialog.branch).into_any_element(),
            ))
            .child(section(
                tr("EXTRA INSTRUCTIONS"),
                field(&dialog.extra).into_any_element(),
            ))
            .when_some(dialog.problem, |el, problem| {
                el.child(
                    div()
                        .text_size(look.small())
                        .text_color(rgb(look.hue(super::look::RED)))
                        .child(problem),
                )
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        look.button("orchestrator-dialog-cancel", tr("Cancel"), false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_overlays(window, cx);
                            })),
                    )
                    .child(
                        look.button("orchestrator-dialog-dispatch", tr("Dispatch"), true)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.submit_dispatch(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Keys while the dialog is open: Enter dispatches, Escape cancels.
    pub(super) fn dialog_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match (
            key,
            self.dialog.is_some(),
            self.confirm.is_some(),
            self.linear_create.is_some(),
        ) {
            ("escape", true, _, _) | ("escape", _, true, _) | ("escape", _, _, true) => {
                self.close_overlays(window, cx)
            }
            ("escape", false, false, false) if self.linear_search.is_some() => {
                self.close_overlays(window, cx)
            }
            ("enter", true, _, _) => {
                self.submit_dispatch(window, cx);
                true
            }
            ("enter", false, false, true) => {
                self.submit_linear_create(window, cx);
                true
            }
            _ => false,
        }
    }
}

pub(super) fn card(look: &super::Look) -> Div {
    let theme = &look.theme;
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(corners::PANEL))
        .bg(rgb(theme.background))
        .border_1()
        .border_color(rgb(theme.active))
        .shadow_lg()
}

fn danger(look: &super::Look, label: &'static str) -> Stateful<Div> {
    let fill = look.hue(super::look::RED);
    div()
        .id(SharedString::from(format!("orchestrator-confirm-{label}")))
        .px_3()
        .py(px(4.))
        .rounded(px(corners::CONTROL))
        .bg(rgb(fill))
        .cursor_pointer()
        .text_color(rgb(look.theme.text_on(fill)))
        .text_size(look.small())
        .child(tr(label))
}

fn item_line(look: &super::Look, item: &Item) -> Div {
    let theme = &look.theme;
    div()
        .flex()
        .items_center()
        .gap_2()
        .p_2()
        .rounded(px(corners::CONTROL))
        .bg(rgb(theme.surface))
        .child(super::list::source_mark(look, item.key.source.provider))
        .child(
            look.mono(item.identifier.clone())
                .text_color(rgb(theme.muted)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(item.title.clone()),
        )
}
