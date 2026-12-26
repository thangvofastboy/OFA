//! The start dialog for a new root task: the goal, the supervisor agent,
//! the role table and every limit. Confirming it is the user's one approval
//! for every sub-agent that stays inside those limits, so the dialog shows
//! all of them before Start.

use super::super::{OrchestratorView, dispatch::card, look::RED, rows::Tab};
use super::{Loaded, ledger_path, profiles, with_env};
use crate::config::{Tasks, corners};
use crate::i18n::{tr, trf};
use crate::ledger::Limits;
use crate::search_input::SearchInput;
use crate::tasks::ProfilePick;
use crate::teleport::AgentKind;
use gpui::{prelude::*, *};
use herdr_client::ConnectTarget;

// The highest limits the dialog offers, the phone's too.
use crate::tasks::{LIMIT_MAX_STEP as MAX_STEP, LIMIT_MAX_TOTAL as MAX_TOTAL};

/// What `ofa task start` (or another caller) fills the dialog with; what
/// it leaves `None` comes from `[tasks]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TaskStartPrefill {
    pub(crate) allowed_kinds: Option<Vec<AgentKind>>,
    /// The claude-swap profiles sub-agents may use; empty allows any.
    pub(crate) allowed_profiles: Option<Vec<String>>,
    /// In millionths of a US dollar.
    pub(crate) budget_micro_usd: Option<i64>,
    pub(crate) goal: String,
    pub(crate) kind: Option<AgentKind>,
    pub(crate) max_depth: Option<u32>,
    pub(crate) max_running: Option<u32>,
    pub(crate) max_total: Option<u32>,
    pub(crate) model: Option<String>,
    /// The supervisor's claude-swap profile; `None` offers Auto.
    pub(crate) profile: Option<ProfilePick>,
}

/// One of the dialog's numeric limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Limit {
    Running,
    Total,
    Depth,
}

impl Limit {
    pub(super) const ALL: [Self; 3] = [Self::Running, Self::Total, Self::Depth];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Running => tr("Running at once"),
            Self::Total => tr("Sub-agents in all"),
            Self::Depth => tr("Nesting depth"),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Total => "total",
            Self::Depth => "depth",
        }
    }

    fn max(self) -> u32 {
        match self {
            Self::Total => MAX_TOTAL,
            Self::Running | Self::Depth => MAX_STEP,
        }
    }

    pub(super) fn get(self, limits: &Limits) -> u32 {
        match self {
            Self::Running => limits.max_running,
            Self::Total => limits.max_total,
            Self::Depth => limits.max_depth,
        }
    }

    fn set(self, limits: &mut Limits, value: u32) {
        let value = value.clamp(1, self.max());
        match self {
            Self::Running => limits.max_running = value,
            Self::Total => limits.max_total = value,
            Self::Depth => limits.max_depth = value,
        }
    }
}

/// The dialog's choices.
pub(crate) struct Dialog {
    pub(in super::super) goal: Entity<SearchInput>,
    pub(in super::super) kind: AgentKind,
    /// `None` until `[tasks]` has been read; Start waits for it.
    pub(in super::super) limits: Option<Limits>,
    pub(in super::super) model: Entity<SearchInput>,
    prefill: TaskStartPrefill,
    pub(in super::super) problem: Option<String>,
    /// The supervisor's claude-swap profile, sent only where one applies.
    pub(in super::super) profile: ProfilePick,
    /// Whether the start is under way.
    pub(in super::super) starting: bool,
}

impl Dialog {
    /// Fills the limits from `[tasks]` the first time they are known, with
    /// what the caller asked for over them.
    pub(super) fn offer(&mut self, loaded: &Loaded) {
        if self.limits.is_some() {
            return;
        }
        let Some(defaults) = &loaded.defaults else {
            return;
        };
        let mut limits = defaults.clone();
        let prefill = &self.prefill;
        for (limit, value) in [
            (Limit::Running, prefill.max_running),
            (Limit::Total, prefill.max_total),
            (Limit::Depth, prefill.max_depth),
        ] {
            if let Some(value) = value {
                limit.set(&mut limits, value);
            }
        }
        if let Some(kinds) = &prefill.allowed_kinds {
            limits.allowed_kinds = kinds.iter().map(|kind| kind.name().to_owned()).collect();
        }
        if let Some(profiles) = &prefill.allowed_profiles {
            limits.allowed_profiles.clone_from(profiles);
        }
        if prefill.budget_micro_usd.is_some() {
            limits.budget_micro_usd = prefill.budget_micro_usd;
        }
        self.limits = Some(limits);
    }
}

/// The kinds a dialog offers: the supervisor's `first` and the kinds
/// `limits` allows, the role table's, and Claude and Codex, once each in
/// that order.
pub(super) fn kinds(loaded: &Loaded, first: AgentKind, limits: Option<&Limits>) -> Vec<AgentKind> {
    let mut kinds = vec![first];
    let allowed = limits
        .into_iter()
        .flat_map(|limits| &limits.allowed_kinds)
        .filter_map(|kind| AgentKind::parse(kind));
    let roles = loaded
        .roles
        .values()
        .filter_map(|agent| Tasks::parse_agent(agent).map(|(kind, _)| kind));
    for kind in allowed
        .chain(roles)
        .chain([AgentKind::Claude, AgentKind::Codex])
    {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

/// Where a root started from the dialog runs and is recorded: the view's
/// target pinned as `ofa task spawn` pins its caller's, so the supervisor's
/// spawns find the session its root names.
fn start_target(target: &ConnectTarget) -> Option<ConnectTarget> {
    OrchestratorView::pin_task_target(target, |name| std::env::var_os(name))
}

/// Whether a root started from the dialog runs on this computer, where a
/// claude-swap profile applies.
fn local_target(target: &ConnectTarget) -> bool {
    matches!(
        start_target(target),
        Some(ConnectTarget::Local | ConnectTarget::Session { .. })
    )
}

impl OrchestratorView {
    /// Opens the start dialog with nothing filled in, unless a dialog is
    /// open: replacing it would drop what the user typed or was reading.
    pub(crate) fn open_blank_task_start(&mut self, cx: &mut Context<Self>) {
        if !self.has_dialog() {
            self.open_task_start(TaskStartPrefill::default(), cx);
        }
    }

    /// Opens the start dialog on the Tasks tab, filled with `prefill`. The
    /// one way in for `ofa task start` and the tab's own New task button;
    /// starting needs the user's click on Start.
    pub(crate) fn open_task_start(&mut self, prefill: TaskStartPrefill, cx: &mut Context<Self>) {
        if self.tab != Tab::Tasks {
            self.select_tab(Tab::Tasks, cx);
        }
        let look = self.look.clone();
        let input = |placeholder: &str, text: &str, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = SearchInput::new(cx);
                input.set_placeholder(placeholder, cx);
                input.set_appearance(look.ui.clone(), look.theme.clone(), cx);
                if !text.is_empty() {
                    input.set_text_selected(text, cx);
                }
                input
            })
        };
        let goal = input(
            tr("What should the supervisor get done?"),
            &prefill.goal,
            cx,
        );
        let model = input(
            tr("Model (the agent's default when empty)"),
            prefill.model.as_deref().unwrap_or_default(),
            cx,
        );
        let profile = prefill.profile.clone().unwrap_or(ProfilePick::Auto);
        let mut dialog = Dialog {
            goal,
            kind: prefill.kind.unwrap_or(AgentKind::Claude),
            limits: None,
            model,
            prefill,
            problem: None,
            profile,
            starting: false,
        };
        dialog.offer(&self.tasks.loaded);
        self.tasks.confirm_cancel = None;
        self.tasks.limits = None;
        self.tasks.switch = None;
        self.tasks.tidy = None;
        self.tasks.start = Some(dialog);
        // The limits and roles shown come from `[tasks]` as read now.
        self.read_tasks(cx);
        cx.notify();
    }

    /// Why Start cannot go yet, if it cannot.
    fn start_problem(&self, dialog: &Dialog, cx: &App) -> Option<String> {
        if dialog.goal.read(cx).text().trim().is_empty() {
            return Some(tr("Write the goal").to_owned());
        }
        if self.snapshot.repo.is_none() {
            return Some(tr("The repository is still being read").to_owned());
        }
        if dialog.limits.is_none() {
            return Some(tr("The limits are still being read").to_owned());
        }
        let model = dialog.model.read(cx).text().trim();
        if !model.is_empty() && !crate::orchestrator::valid_model(model) {
            return Some(trf("Not a model name: {}", &[&model]));
        }
        if start_target(&self.request.target).is_none() {
            return Some(tr("Tasks need a local or SSH Herdr session").to_owned());
        }
        None
    }

    /// Starts the root task the dialog describes on the background
    /// executor, as the user confirmed it.
    pub(in super::super) fn submit_task_start(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &self.tasks.start else {
            return;
        };
        if dialog.starting {
            return;
        }
        let problem = self.start_problem(dialog, cx);
        let (Some(limits), Some(repo), Some(target), None) = (
            dialog.limits.clone(),
            self.snapshot.repo.as_ref(),
            start_target(&self.request.target),
            problem.clone(),
        ) else {
            if let Some(dialog) = &mut self.tasks.start {
                dialog.problem = problem;
            }
            cx.notify();
            return;
        };
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            if let Some(dialog) = &mut self.tasks.start {
                dialog.problem = Some(tr("OFA's ledger is not running").to_owned());
            }
            cx.notify();
            return;
        };
        let repo_key = match &repo.repository {
            crate::orchestrator::Repository::Local(git_dir) => {
                git_dir.to_string_lossy().into_owned()
            }
            crate::orchestrator::Repository::Ssh { git_dir, .. } => git_dir.clone(),
        };
        let model = dialog.model.read(cx).text().trim().to_owned();
        let company = crate::company::active(cx);
        let request = crate::tasks::StartRequest {
            spend: crate::company::spend(&company, cx),
            company,
            effort: None,
            goal: dialog.goal.read(cx).text().trim().to_owned(),
            kind: dialog.kind,
            limits,
            model: (!model.is_empty()).then_some(model),
            profile: profiles::start_pick(
                dialog.kind,
                local_target(&self.request.target),
                !self.tasks.loaded.profiles.is_empty(),
                &dialog.profile,
            ),
            repo_key,
            repo_remote: repo.remote.as_ref().map(|remote| remote.url.clone()),
            target,
            workspace_id: self.request.workspace_id.clone(),
        };
        if let Some(dialog) = &mut self.tasks.start {
            dialog.starting = true;
            dialog.problem = None;
        }
        cx.notify();
        let config = self.tasks.config.clone();
        let task = cx.background_executor().spawn(async move {
            with_env(&ledger, config, |env| crate::tasks::start(env, &request))
        });
        cx.spawn(async move |this, cx| {
            let started = task.await;
            let _ = this.update(cx, |this, cx| {
                // Only the dialog that sent it is still starting: a newer
                // one, or none, keeps its text and gets no stale answer.
                let sender = this.tasks.start.as_mut().filter(|dialog| dialog.starting);
                match started {
                    Ok(started) => {
                        if sender.is_some() {
                            this.tasks.start = None;
                        }
                        this.set_selected(Some(started.id), cx);
                        let text = trf(
                            "Started task {} on branch {}",
                            &[&started.id, &started.branch],
                        );
                        this.tasks.outcome = Some(Ok(match started.warning {
                            Some(warning) => format!("{text} \u{2014} {warning}"),
                            None => text,
                        }));
                    }
                    Err(error) => match sender {
                        Some(dialog) => {
                            dialog.starting = false;
                            dialog.problem = Some(error.to_string());
                        }
                        None => this.tasks.outcome = Some(Err(error.to_string())),
                    },
                }
                this.read_tasks(cx);
            });
        })
        .detach();
    }

    pub(super) fn render_task_start(&self, dialog: &Dialog, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let loaded = &self.tasks.loaded;
        let section =
            |title: &'static str| div().flex().flex_col().gap_1().child(look.label(title));
        let field = |input: &Entity<SearchInput>| {
            div()
                .px_2()
                .py(px(4.))
                .rounded(px(corners::control()))
                .bg(rgb(theme.background))
                .border_1()
                .border_color(rgb(theme.active))
                .child(input.clone())
        };
        let repo = self.snapshot.repo.as_ref().map_or_else(
            || tr("Reading\u{2026}").to_owned(),
            |repo| repo.main_root.clone(),
        );
        let kinds = kinds(loaded, dialog.kind, dialog.limits.as_ref());
        let supervisor = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(kinds.iter().map(|&kind| {
                look.button(
                    SharedString::from(format!("task-start-kind-{}", kind.name())),
                    kind.name(),
                    kind == dialog.kind,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(dialog) = &mut this.tasks.start {
                        dialog.kind = kind;
                    }
                    cx.notify();
                }))
            }));
        let roles = div()
            .id("task-start-roles")
            .debug_selector(|| "task-start-roles".into())
            .flex()
            .flex_col()
            .children(loaded.roles.iter().map(|(role, agent)| {
                div()
                    .flex()
                    .gap_3()
                    .child(div().w(px(90.)).flex_none().truncate().child(role.clone()))
                    .child(look.mono(agent.clone()))
            }));
        let profile = (dialog.kind == AgentKind::Claude
            && local_target(&self.request.target)
            && !loaded.profiles.is_empty())
        .then(|| {
            let picker = self.render_profile_picker(
                "task-start-profile",
                Some(&dialog.profile),
                None,
                |this: &mut Self, pick, cx| {
                    if let Some(dialog) = &mut this.tasks.start {
                        dialog.profile = pick;
                    }
                    cx.notify();
                },
                cx,
            );
            let hint = profiles::outside(&dialog.profile, dialog.limits.as_ref()).then(|| {
                look.muted(tr(
                    "The supervisor may use a profile its sub-agents may not",
                ))
            });
            section(tr("Claude profile"))
                .id("task-start-profile")
                .debug_selector(|| "task-start-profile".into())
                .child(picker)
                .children(hint)
        });
        let limits = match &dialog.limits {
            None => look
                .muted(tr("Reading the limits\u{2026}"))
                .into_any_element(),
            Some(limits) => self.render_limits(limits, &kinds, cx),
        };
        let problem = dialog
            .problem
            .clone()
            .or_else(|| self.start_problem(dialog, cx));
        let ready = problem.is_none() && !dialog.starting;
        card(look)
            .id("task-start")
            .debug_selector(|| "task-start-card".into())
            .w_full()
            .max_w(px(560.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("New task")),
            )
            .child(look.muted(tr(
                "A supervisor agent plans the goal and starts sub-agents. Starting confirms \
                 every sub-agent that stays inside these limits; beyond one, it waits for your \
                 approval.",
            )))
            .child(section(tr("Goal")).child(field(&dialog.goal)))
            .child(section(tr("Repository")).child(look.mono(repo)))
            .child(
                section(tr("Supervisor"))
                    .child(supervisor)
                    .child(field(&dialog.model)),
            )
            .children(profile)
            .child(section(tr("Roles")).child(roles))
            .child(section(tr("Limits")).child(limits))
            .children(problem.map(|problem| {
                div()
                    .text_size(look.small())
                    .text_color(rgb(look.hue(RED)))
                    .child(problem)
            }))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        look.button("task-start-cancel", tr("Cancel"), false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_task_dialogs(window, cx);
                            })),
                    )
                    .child(
                        look.button(
                            "task-start-go",
                            if dialog.starting {
                                tr("Starting\u{2026}")
                            } else {
                                tr("Start")
                            },
                            ready,
                        )
                        .debug_selector(|| "task-start-go".into())
                        .when(ready, |el| {
                            el.on_click(cx.listener(|this, _, _, cx| this.submit_task_start(cx)))
                        }),
                    ),
            )
            .into_any_element()
    }

    /// The limit rows of the dialog that is open; their steppers and
    /// toggles change the limits it edits.
    pub(super) fn render_limits(
        &self,
        limits: &Limits,
        kinds: &[AgentKind],
        cx: &Context<Self>,
    ) -> AnyElement {
        let look = &self.look;
        let stepper = |limit: Limit| {
            let value = limit.get(limits);
            let step = move |delta: i64| {
                cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                    if let Some(limits) = this.tasks.editing_limits() {
                        let next = (i64::from(limit.get(limits)) + delta).max(1);
                        limit.set(limits, u32::try_from(next).unwrap_or(1));
                    }
                    cx.notify();
                })
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().truncate().child(limit.label()))
                .child(
                    look.button(
                        SharedString::from(format!("task-limit-{}-less", limit.id())),
                        "\u{2212}",
                        false,
                    )
                    .on_click(step(-1)),
                )
                .child(
                    div()
                        .w(px(36.))
                        .flex()
                        .justify_center()
                        .child(look.mono(value.to_string())),
                )
                .child(
                    look.button(
                        SharedString::from(format!("task-limit-{}-more", limit.id())),
                        "+",
                        false,
                    )
                    .on_click(step(1)),
                )
        };
        let allowed = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(kinds.iter().map(|&kind| {
                let on = limits
                    .allowed_kinds
                    .iter()
                    .any(|allowed| allowed == kind.name());
                look.toggle(
                    SharedString::from(format!("task-allow-{}", kind.name())),
                    kind.name(),
                    on,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(limits) = this.tasks.editing_limits() {
                        let name = kind.name();
                        if let Some(at) = limits.allowed_kinds.iter().position(|k| k == name) {
                            limits.allowed_kinds.remove(at);
                        } else {
                            limits.allowed_kinds.push(name.to_owned());
                        }
                    }
                    cx.notify();
                }))
            }));
        let budget = match limits.budget_micro_usd {
            Some(micro) => trf("Budget: ${}", &[&format!("{:.2}", micro as f64 / 1e6)]),
            None => tr("No budget").to_owned(),
        };
        div()
            .id("task-start-limits")
            .debug_selector(|| "task-start-limits".into())
            .flex()
            .flex_col()
            .gap_1()
            .children(Limit::ALL.map(stepper))
            .child(look.muted(tr("Agent kinds that start without approval")))
            .child(allowed)
            .children(self.render_profile_chips(limits, cx))
            .child(look.muted(budget))
            .child(look.muted(tr(
                "A budget counts only the Claude and Codex spend OFA can measure",
            )))
            .into_any_element()
    }
}
