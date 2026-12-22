//! The Tasks tab: the agent dispatch hub's task trees from OFA's ledger,
//! with approval cards for requests over a limit, a task's prompt and
//! report and actions, cancelling with a confirmation, the start dialog for
//! a new root task (docs/plans/2026-12-21-agent-dispatch-hub.md), and a
//! tree's Edit limits and Clean up worktrees dialogs
//! (docs/plans/2026-12-22-task-actions.md), and the claude-swap profile
//! choices with the Change profile dialog
//! (docs/plans/2026-12-22-task-profiles.md).
//!
//! Every ledger read and every engine call runs on the background executor;
//! answers are fenced by a counter so an older read never replaces a newer
//! one. Render only draws what the last answer brought.

pub(super) mod actions;
pub(super) mod limits;
pub(super) mod profiles;
pub(super) mod progress;
mod render;
mod start;
pub(super) mod switch;
pub(super) mod tidy;
pub(super) mod tree;

pub(crate) use start::TaskStartPrefill;

use super::{OrchestratorView, rows::Tab};
use crate::i18n::trf;
use crate::ledger::{Limits, Reason, Store, Task, TaskState};
use crate::search_input::SearchInput;
use crate::teleport::AgentKind;
use gpui::{prelude::*, *};
use herdr_client::ConnectTarget;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};
use tree::{Row, Tree};

/// How often a shown tab reads the ledger again.
const TICK: Duration = Duration::from_secs(5);
/// The newest roots the tab lists.
const MAX_ROOTS: usize = 50;

/// What one read of the ledger and the config brought.
#[derive(Clone, Debug, Default)]
pub(crate) struct Loaded {
    /// The limits a new root is offered, from `[tasks]`.
    pub(crate) defaults: Option<Limits>,
    /// claude-swap's profiles, names and use only; empty without
    /// claude-swap, which hides every profile control.
    pub(crate) profiles: Vec<profiles::ProfileRow>,
    /// `[tasks.roles]` over the built-in roles: role, then `kind[:model]`.
    pub(crate) roles: BTreeMap<String, String>,
    /// The newest roots first.
    pub(crate) trees: Vec<Tree>,
}

/// What the tab knows and is doing.
#[derive(Default)]
pub(crate) struct Panel {
    /// Counts reads, so an answer to an older one is dropped.
    pub(super) asked: u64,
    /// Tasks with an approve, deny or cancel under way.
    pub(super) busy: HashSet<i64>,
    /// `[tasks]` for the read; `None` reads the app's. Tests set it so no
    /// real config file is read.
    pub(super) config: Option<crate::config::Tasks>,
    /// The task whose cancel waits for the user's confirmation.
    pub(super) confirm_cancel: Option<i64>,
    /// Which of the shown tree's tasks the Tasks tab lists.
    pub(super) filter: tree::Filter,
    /// claude-swap's home for the read; `None` reads the user's. Tests
    /// point it elsewhere.
    pub(super) home: Option<PathBuf>,
    /// The tree row the pointer is over, which shows its row actions.
    pub(super) hovered: Option<i64>,
    /// The ledger file; `None` reads the app's. Tests point it elsewhere.
    pub(super) ledger: Option<PathBuf>,
    /// The Edit limits dialog, while open.
    pub(super) limits: Option<limits::Dialog>,
    pub(super) loaded: Loaded,
    pub(super) loading: bool,
    /// The message field of the selected running task, made with the first
    /// read so render never makes it.
    pub(super) message: Option<Entity<SearchInput>>,
    /// The last action's outcome as display text: what it did, or why it
    /// failed.
    pub(super) outcome: Option<Result<String, String>>,
    /// The roots whose trees are paused, as of the last read.
    pub(super) paused: HashSet<i64>,
    /// The task whose Approve as or Re-run as choices are open.
    pub(super) profile_menu: Option<i64>,
    /// Why the last read failed.
    pub(super) read_error: Option<String>,
    pub(super) refresh: Option<gpui::Task<()>>,
    /// How many worktrees the last clean up scan of each root found
    /// removable, less those removed since.
    pub(super) removable: HashMap<i64, usize>,
    /// The tasks that have a re-run already, as of the last read.
    pub(super) retried: HashSet<i64>,
    /// The root whose tree the Tasks tab shows.
    pub(super) root: Option<i64>,
    pub(super) rows: Vec<Row>,
    pub(super) selected: Option<i64>,
    pub(super) start: Option<start::Dialog>,
    pub(super) started: bool,
    /// The Change profile dialog, while open.
    pub(super) switch: Option<switch::Dialog>,
    /// The Clean up worktrees dialog, while open.
    pub(super) tidy: Option<tidy::Dialog>,
    /// What each open root's tree, and the shown one's, uses of its limits,
    /// as of the last read.
    pub(super) usage: HashMap<i64, crate::tasks::TreeUsage>,
}

impl Panel {
    /// Whether one of the tab's dialogs is open.
    pub(crate) fn has_dialog(&self) -> bool {
        self.start.is_some()
            || self.confirm_cancel.is_some()
            || self.limits.is_some()
            || self.switch.is_some()
            || self.tidy.is_some()
    }

    /// Whether the start dialog, whose fields take keys, is open.
    pub(crate) fn has_fields(&self) -> bool {
        self.start.is_some()
    }

    /// Whether the message field holds the keyboard, so the view's list
    /// keys leave what is typed alone.
    pub(crate) fn typing(&self, window: &Window, cx: &App) -> bool {
        self.message
            .as_ref()
            .is_some_and(|input| input.read(cx).focus.is_focused(window))
    }

    fn task(&self, id: i64) -> Option<&Task> {
        self.loaded
            .trees
            .iter()
            .flat_map(|tree| &tree.tasks)
            .find(|task| task.id == id)
    }

    /// The limits of the tree that holds task `id`, as of the last read.
    fn limits_of(&self, id: i64) -> Option<&Limits> {
        self.loaded
            .trees
            .iter()
            .find(|tree| tree.tasks.iter().any(|task| task.id == id))
            .and_then(|tree| tree.limits.as_ref())
    }

    /// The limits the open dialog edits: the Edit limits dialog's new ones,
    /// else the start dialog's.
    fn editing_limits(&mut self) -> Option<&mut Limits> {
        if let Some(dialog) = &mut self.limits {
            return Some(&mut dialog.new);
        }
        self.start
            .as_mut()
            .and_then(|dialog| dialog.limits.as_mut())
    }
}

/// The ledger file the tab reads: `ledger`, else the app's.
fn ledger_path(ledger: Option<&Path>) -> Option<PathBuf> {
    ledger
        .map(ToOwned::to_owned)
        .or_else(|| crate::ledger::global().map(|ledger| ledger.path().to_owned()))
}

/// What a read brought beside [`Loaded`]: which trees are paused, which
/// tasks have a re-run, and what the open trees, and the shown one, use of
/// their limits.
#[derive(Debug, Default)]
struct Controls {
    paused: HashSet<i64>,
    retried: HashSet<i64>,
    usage: HashMap<i64, crate::tasks::TreeUsage>,
}

/// Reads the newest roots' trees, whether each is paused, the usage of the
/// open ones and of root `shown`, the `[tasks]` config, and claude-swap's
/// profiles under `home`. Blocks.
fn read(
    ledger: Option<&Path>,
    config: crate::config::Tasks,
    home: Option<&Path>,
    shown: Option<i64>,
) -> Result<(Loaded, Controls), crate::tasks::Error> {
    let mut controls = Controls::default();
    let mut loaded = Loaded {
        defaults: Some(crate::tasks::default_limits(&config)),
        profiles: profiles::read(home),
        roles: config.roles(),
        trees: Vec::new(),
    };
    let Some(path) = ledger else {
        return Ok((loaded, controls));
    };
    let store = Store::open(path)?;
    for root in store.roots(MAX_ROOTS)? {
        let limits = store.limits(root.id)?;
        let tasks = store.tasks_of_root(root.id)?;
        if store.is_paused(root.id)? {
            controls.paused.insert(root.id);
        }
        // Only a sub-task that ended not done can be re-run.
        for task in &tasks {
            let ended = matches!(
                task.state,
                TaskState::Failed | TaskState::Cancelled | TaskState::FinishedUnreported
            );
            if ended && task.parent_id.is_some() && store.retried(task.id)?.is_some() {
                controls.retried.insert(task.id);
            }
        }
        if !root.state.is_terminal() || shown == Some(root.id) {
            // Spend is only shown: a failed read leaves the gauges at zero
            // rather than failing the tab.
            match usage(path, &config, root.id) {
                Ok(usage) => {
                    controls.usage.insert(root.id, usage);
                }
                Err(error) => tracing::warn!(%error, "The Tasks tab cannot read a tree's usage"),
            }
        }
        loaded.trees.push(Tree { limits, tasks });
    }
    Ok((loaded, controls))
}

/// What root `root`'s tree uses of its limits. Reads only the ledger, so
/// the engine's environment reaches no host and installs no guard. Blocks.
fn usage(
    ledger: &Path,
    config: &crate::config::Tasks,
    root: i64,
) -> crate::tasks::Result<crate::tasks::TreeUsage> {
    let cancelled = AtomicBool::new(false);
    let connect = |_: &ConnectTarget| -> Option<crate::teleport::Host> { None };
    let guard = |_: &crate::guard::RunRef, _: &Path| {};
    crate::tasks::usage(
        &crate::tasks::Env {
            cancelled: &cancelled,
            config,
            connect: &connect,
            guard: &guard,
            home: None,
            ledger,
            policy_home: None,
        },
        root,
    )
}

/// `[tasks]` as the app started with it; the built-in table when the file
/// cannot be read, as the task watcher does. Blocks.
fn load_config() -> crate::config::Tasks {
    crate::config::Config::load_startup()
        .map(|config| config.tasks)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "The Tasks tab cannot read the config; using defaults");
            crate::config::Tasks::default()
        })
}

/// Runs `run` with the environment the task engine needs, as the task
/// watcher builds it, with `config` for `[tasks]` (the app's when `None`).
/// Blocks: call it only off the UI thread.
// shortcut: mirrors the private `tasks::worker::with_env`; use it once the
// engine exports it.
fn with_env<T>(
    ledger: &Path,
    config: Option<crate::config::Tasks>,
    run: impl FnOnce(&crate::tasks::Env<'_>) -> T,
) -> T {
    let config = config.unwrap_or_else(load_config);
    let home = crate::config::home().ok();
    let cancelled = AtomicBool::new(false);
    let connect = |target: &ConnectTarget| {
        crate::teleport::host_for(target)
            .inspect_err(|error| tracing::warn!(%error, "The Tasks tab cannot reach a host"))
            .ok()
    };
    run(&crate::tasks::Env {
        cancelled: &cancelled,
        config: &config,
        connect: &connect,
        guard: &crate::guard::install_for_dispatch,
        home: home.as_deref(),
        ledger,
        policy_home: home.as_deref(),
    })
}

/// What the user asked of a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Approve,
    Cancel,
    Deny,
    /// Sends the message field's text to a running task's own agent.
    Message,
    /// Pauses a root's tree.
    Pause,
    /// Resumes a root's paused tree.
    Resume,
    /// Re-runs a sub-task that ended not done.
    Retry,
}

impl OrchestratorView {
    /// Reads the tasks the first time the tab shows, and keeps them fresh
    /// while it is on screen.
    pub(super) fn ensure_tasks(&mut self, cx: &mut Context<Self>) {
        if !self.tasks.started {
            self.tasks.started = true;
            self.read_tasks(cx);
        }
        if self.tasks.refresh.is_none() {
            self.tasks.refresh = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    let tick = this.update(cx, |this, cx| {
                        if this.tab == Tab::Tasks && this.visible && !this.tasks.loading {
                            this.read_tasks(cx);
                        }
                    });
                    if tick.is_err() {
                        return;
                    }
                }
            }));
        }
    }

    /// Starts a read and returns its number.
    pub(super) fn tasks_ask(&mut self, cx: &mut Context<Self>) -> u64 {
        self.tasks.asked = self.tasks.asked.wrapping_add(1);
        self.tasks.loading = true;
        cx.notify();
        self.tasks.asked
    }

    /// Reads the ledger and `[tasks]` on the background executor.
    pub(super) fn read_tasks(&mut self, cx: &mut Context<Self>) {
        let asked = self.tasks_ask(cx);
        let ledger = ledger_path(self.tasks.ledger.as_deref());
        let config = self.tasks.config.clone();
        let home = self.tasks.home.clone();
        // The picked root, else the one the strip shows first, so an ended
        // tree on screen still gets its gauges.
        let trees = &self.tasks.loaded.trees;
        let shown = self.tasks.root.or_else(|| {
            let first = tree::strip(trees).into_iter().next()?;
            trees
                .get(first)?
                .tasks
                .iter()
                .map(|task| task.root_id)
                .next()
        });
        let task = cx.background_executor().spawn(async move {
            let home = home.or_else(|| crate::config::home().ok());
            read(
                ledger.as_deref(),
                config.unwrap_or_else(load_config),
                home.as_deref(),
                shown,
            )
        });
        cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |this, cx| match read {
                Ok((loaded, controls)) => {
                    // Only the latest read's controls replace the shown ones.
                    if this.tasks_answer(asked, Ok(loaded), cx) {
                        this.tasks.paused = controls.paused;
                        this.tasks.retried = controls.retried;
                        this.tasks.usage = controls.usage;
                    }
                }
                Err(error) => {
                    this.tasks_answer(asked, Err(error), cx);
                }
            });
        })
        .detach();
    }

    /// Ends read `asked` with `loaded`, if it is still the latest.
    pub(super) fn tasks_answer(
        &mut self,
        asked: u64,
        loaded: Result<Loaded, crate::tasks::Error>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.tasks.asked != asked {
            return false;
        }
        self.tasks.loading = false;
        if self.tasks.message.is_none() {
            let look = self.look.clone();
            self.tasks.message = Some(cx.new(|cx| {
                let mut input = SearchInput::new(cx);
                input.set_placeholder(crate::i18n::tr("Message to agent\u{2026}"), cx);
                input.set_appearance(look.ui, look.theme, cx);
                input
            }));
        }
        match loaded {
            Ok(loaded) => {
                self.tasks.read_error = None;
                self.tasks.rows = tree::rows(&loaded.trees);
                self.tasks.loaded = loaded;
                if let Some(dialog) = &mut self.tasks.start {
                    dialog.offer(&self.tasks.loaded);
                }
            }
            Err(error) => self.tasks.read_error = Some(error.to_string()),
        }
        // A pick the read no longer lists is dropped.
        let selected = self
            .tasks
            .selected
            .filter(|&id| self.tasks.task(id).is_some());
        let root = self.tasks.root.filter(|&id| self.tasks.task(id).is_some());
        self.set_selected(selected, cx);
        self.tasks.root = root;
        cx.notify();
        true
    }

    /// How many tasks the tab lists.
    pub(super) fn tasks_count(&self) -> usize {
        self.tasks.rows.len()
    }

    pub(super) fn select_task(&mut self, id: i64, cx: &mut Context<Self>) {
        self.set_selected((self.tasks.selected != Some(id)).then_some(id), cx);
        cx.notify();
    }

    /// Picks task `id`, or none. Another task than the one picked starts
    /// with an empty message field, so text typed for one agent never goes
    /// to another.
    fn set_selected(&mut self, id: Option<i64>, cx: &mut Context<Self>) {
        if self.tasks.selected != id
            && let Some(input) = self.tasks.message.clone()
        {
            input.update(cx, |input, cx| input.clear(cx));
        }
        self.tasks.selected = id;
    }

    /// Shows root `id`'s tree, nothing in it picked yet.
    fn show_root(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.tasks.root != Some(id) {
            self.tasks.root = Some(id);
            self.set_selected(None, cx);
            self.tasks.hovered = None;
            cx.notify();
        }
    }

    /// Asks the user to confirm cancelling task `id`.
    pub(super) fn ask_cancel_task(&mut self, id: i64, cx: &mut Context<Self>) {
        if self
            .tasks
            .task(id)
            .is_some_and(|task| !task.state.is_terminal())
        {
            self.tasks.confirm_cancel = Some(id);
            cx.notify();
        }
    }

    /// Opens the confirm for cancelling task `id`, as `ofa task cancel`
    /// asks. A task the tab has not loaded is read from the ledger on the
    /// background executor first. `answer` learns whether the confirm
    /// opened, or why not: no such task, one that already ended, or a ledger
    /// failure. It is dropped unanswered when the view closes first.
    pub(crate) fn ask_cancel_task_by_id(
        &mut self,
        id: i64,
        answer: impl FnOnce(crate::tasks::Result<()>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(state) = self.tasks.task(id).map(|task| task.state) {
            answer(self.open_cancel(id, state, cx));
            return;
        }
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            answer(Err(crate::tasks::Error::NotFound { id }));
            return;
        };
        let read = cx
            .background_executor()
            .spawn(async move { Store::open(&ledger).and_then(|store| store.task(id)) });
        cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |this, cx| {
                let opened = found
                    .map_err(crate::tasks::Error::from)
                    .and_then(|task| task.ok_or(crate::tasks::Error::NotFound { id }))
                    .and_then(|task| this.open_cancel(id, task.state, cx));
                if opened.is_ok() {
                    // The confirm counts the tree's open tasks from a read.
                    this.read_tasks(cx);
                }
                answer(opened);
            });
        })
        .detach();
    }

    /// Shows task `id` on the Tasks tab, as `ofa task open` and the narrow
    /// sub-tab's buttons ask: picks its root, then the task. A task the tab
    /// has not loaded is read from the ledger on the background executor
    /// first. `answer` learns whether the id exists, or the ledger failure;
    /// it is dropped unanswered when the view closes first.
    pub(crate) fn show_task_by_id(
        &mut self,
        id: i64,
        answer: impl FnOnce(crate::tasks::Result<()>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(root) = self.tasks.task(id).map(|task| task.root_id) {
            self.pick_task(id, root, cx);
            answer(Ok(()));
            return;
        }
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            answer(Err(crate::tasks::Error::NotFound { id }));
            return;
        };
        let read = cx
            .background_executor()
            .spawn(async move { Store::open(&ledger).and_then(|store| store.task(id)) });
        cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |this, cx| {
                let shown = found
                    .map_err(crate::tasks::Error::from)
                    .and_then(|task| task.ok_or(crate::tasks::Error::NotFound { id }))
                    .map(|task| {
                        this.pick_task(id, task.root_id, cx);
                        // The tree is read so the picks are listed.
                        this.read_tasks(cx);
                    });
                answer(shown);
            });
        })
        .detach();
    }

    /// Picks task `id` of root `root`; unlike a click, never unpicks it.
    fn pick_task(&mut self, id: i64, root: i64, cx: &mut Context<Self>) {
        if self.tab != Tab::Tasks {
            self.select_tab(Tab::Tasks, cx);
        }
        self.tasks.root = Some(root);
        self.set_selected(Some(id), cx);
        cx.notify();
    }

    /// Shows the confirm for cancelling task `id`, now in `state`, on the
    /// Tasks tab; a task that ended has nothing to cancel. Refused while
    /// another dialog is open, which a read of an unloaded task can find
    /// opened since the command was checked: the confirm would not show.
    fn open_cancel(
        &mut self,
        id: i64,
        state: TaskState,
        cx: &mut Context<Self>,
    ) -> crate::tasks::Result<()> {
        if state.is_terminal() {
            return Err(crate::tasks::Error::NotOpen { id });
        }
        if self.has_dialog() {
            return Err(crate::tasks::Error::DialogOpen);
        }
        if self.tab != Tab::Tasks {
            self.select_tab(Tab::Tasks, cx);
        }
        self.tasks.confirm_cancel = Some(id);
        cx.notify();
        Ok(())
    }

    /// `target` as tasks record and reach it, so a task stays on the
    /// session it started on whatever later resolves `Local`. `Local`
    /// follows the app's `HERDR_SESSION`, pinned here to its name; with
    /// `HERDR_SOCKET_PATH` or `HERDR_CLIENT_SOCKET_PATH` set its session is
    /// unknown, as the watcher reads it, so it is refused. A development
    /// session, a socket and WSL are refused too: `herdr` cannot script
    /// them, and a development session's name would read back as the
    /// release session of that name. `var` reads the app's environment.
    pub(crate) fn pin_task_target(
        target: &ConnectTarget,
        var: impl Fn(&str) -> Option<OsString>,
    ) -> Option<ConnectTarget> {
        match target {
            ConnectTarget::Local => {
                if var("HERDR_SOCKET_PATH").is_some() || var("HERDR_CLIENT_SOCKET_PATH").is_some() {
                    return None;
                }
                Some(
                    match var("HERDR_SESSION").and_then(|name| name.into_string().ok()) {
                        Some(name) => ConnectTarget::Session {
                            name,
                            development: false,
                        },
                        None => ConnectTarget::Local,
                    },
                )
            }
            ConnectTarget::Session {
                development: false, ..
            }
            | ConnectTarget::Ssh { .. } => Some(target.clone()),
            _ => None,
        }
    }

    /// Closes the tab's dialogs; whether one was open.
    pub(super) fn close_task_dialogs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let open = self.tasks.start.take().is_some()
            | self.tasks.confirm_cancel.take().is_some()
            | self.tasks.limits.take().is_some()
            | self.tasks.switch.take().is_some()
            | self.tasks.tidy.take().is_some();
        if open {
            window.focus(&self.focus, cx);
            cx.notify();
        }
        open
    }

    /// Keys while one of the tab's dialogs is open: Escape closes it.
    pub(super) fn tasks_dialog_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match key {
            "escape" => self.close_task_dialogs(window, cx),
            _ => false,
        }
    }

    /// Carries out `act` on task `id` on the background executor; the
    /// tasks are read again when it ends. Approving can take as long as
    /// its agent's launch. A message takes the field's text as it is now;
    /// an empty one sends nothing.
    pub(super) fn act_on_task(&mut self, id: i64, act: Act, cx: &mut Context<Self>) {
        self.act_with_profile(id, act, None, cx);
    }

    /// [`Self::act_on_task`] with the profile Approve as or Re-run as
    /// picked; `None` keeps the one the task asked for. Other acts ignore
    /// it.
    pub(super) fn act_with_profile(
        &mut self,
        id: i64,
        act: Act,
        profile: Option<crate::tasks::ProfilePick>,
        cx: &mut Context<Self>,
    ) {
        let text = match act {
            Act::Message => match self.message_text(cx) {
                Some(text) => text,
                None => return,
            },
            _ => String::new(),
        };
        if !self.tasks.busy.insert(id) {
            return;
        }
        self.tasks.confirm_cancel = None;
        self.tasks.profile_menu = None;
        let Some(ledger) = ledger_path(self.tasks.ledger.as_deref()) else {
            self.tasks.busy.remove(&id);
            self.tasks.outcome = Some(Err(
                crate::i18n::tr("OFA's ledger is not running").to_owned()
            ));
            cx.notify();
            return;
        };
        cx.notify();
        let config = self.tasks.config.clone();
        let sent = text.clone();
        let task = cx.background_executor().spawn(async move {
            with_env(
                &ledger,
                config,
                |env| -> Result<String, crate::tasks::Error> {
                    match act {
                        Act::Approve => crate::tasks::approve(env, id, profile)
                            .map(|spawned| placed(&spawned, None)),
                        Act::Deny => {
                            crate::tasks::deny(env, id).map(|()| trf("Denied task {}", &[&id]))
                        }
                        Act::Cancel => crate::tasks::cancel(env, id).map(|done| cancelled(&done)),
                        Act::Message => crate::tasks::message(env, id, &text)
                            .map(|()| trf("Sent the message to task {}", &[&id])),
                        Act::Pause => crate::tasks::pause(env, id)
                            .map(|()| trf("Paused the tree of task {}", &[&id])),
                        Act::Resume => crate::tasks::resume(env, id)
                            .map(|()| trf("Resumed the tree of task {}", &[&id])),
                        Act::Retry => crate::tasks::retry(env, id, profile)
                            .map(|spawned| placed(&spawned, Some(id))),
                    }
                },
            )
        });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                this.tasks.busy.remove(&id);
                if act == Act::Message && outcome.is_ok() {
                    this.clear_message(&sent, cx);
                }
                this.tasks.outcome = Some(outcome.map_err(|error| error.to_string()));
                this.read_tasks(cx);
            });
        })
        .detach();
    }

    /// The message field's text, trimmed; `None` when empty.
    fn message_text(&self, cx: &App) -> Option<String> {
        let input = self.tasks.message.as_ref()?;
        let text = input.read(cx).text().trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    /// Empties the message field once `sent` went, unless it holds new
    /// text typed meanwhile.
    fn clear_message(&mut self, sent: &str, cx: &mut Context<Self>) {
        if let Some(input) = self.tasks.message.clone()
            && input.read(cx).text().trim() == sent
        {
            input.update(cx, |input, cx| input.clear(cx));
        }
    }

    /// Re-runs task `id`. A sub-task re-runs in place; a root opens the
    /// start dialog filled with its goal, agent and limits, so the
    /// company's rules are checked again when the user starts it.
    pub(super) fn retry_task(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(task) = self.tasks.task(id) else {
            return;
        };
        if task.parent_id.is_some() {
            self.act_on_task(id, Act::Retry, cx);
            return;
        }
        let limits = self.tasks.limits_of(id);
        let prefill = TaskStartPrefill {
            allowed_kinds: limits.map(|limits| {
                limits
                    .allowed_kinds
                    .iter()
                    .filter_map(|kind| AgentKind::parse(kind))
                    .collect()
            }),
            allowed_profiles: limits.map(|limits| limits.allowed_profiles.clone()),
            budget_micro_usd: limits.and_then(|limits| limits.budget_micro_usd),
            goal: task.prompt.clone(),
            kind: AgentKind::parse(&task.kind),
            max_depth: limits.map(|limits| limits.max_depth),
            max_running: limits.map(|limits| limits.max_running),
            max_total: limits.map(|limits| limits.max_total),
            model: task.model.clone(),
            profile: task.profile.clone().map(crate::tasks::ProfilePick::Named),
        };
        self.open_task_start(prefill, cx);
    }
}

/// What approving a task, or re-running task `retry_of`, placed, in
/// words. A paused tree queues it, which is said rather than "starting".
pub(super) fn placed(spawned: &crate::tasks::Spawned, retry_of: Option<i64>) -> String {
    let id = spawned.id;
    let paused = spawned.reason == Some(Reason::Paused);
    match (retry_of, spawned.state) {
        (None, TaskState::AwaitingApproval) => {
            trf("Task {} still waits: the task limit is used up", &[&id])
        }
        (None, TaskState::Queued) if paused => trf(
            "Approved task {}; its tree is paused, so it starts once resumed",
            &[&id],
        ),
        (None, TaskState::Queued) => trf(
            "Approved task {}; it starts when the task it waits on is done",
            &[&id],
        ),
        (None, TaskState::Cancelled) => trf(
            "Task {} was cancelled: the task it waited on did not finish",
            &[&id],
        ),
        (None, _) => trf("Approved task {}; its agent is starting", &[&id]),
        (Some(of), TaskState::AwaitingApproval) => trf(
            "Task {} re-runs task {}; it waits for your approval",
            &[&id, &of],
        ),
        (Some(of), TaskState::Queued) if paused => trf(
            "Task {} re-runs task {}; its tree is paused, so it starts once resumed",
            &[&id, &of],
        ),
        (Some(of), TaskState::Queued) => trf(
            "Task {} re-runs task {}; it starts when the task it waits on is done",
            &[&id, &of],
        ),
        (Some(of), TaskState::Cancelled) => trf(
            "Task {} re-runs task {} but was cancelled: the task it waited on did not finish",
            &[&id, &of],
        ),
        (Some(of), _) => trf(
            "Task {} re-runs task {}; its agent is starting",
            &[&id, &of],
        ),
    }
}

/// What cancelling a task did, in words.
fn cancelled(done: &crate::tasks::Cancelled) -> String {
    match done.cancelled.len() {
        0 => trf("Cancelled task {}", &[&done.id]),
        subs => trf("Cancelled task {} and {} sub-tasks", &[&done.id, &subs]),
    }
}
