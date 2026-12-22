//! The app's side of the phone's task calls. Ledger reads and the task
//! engine block on SQLite, Git and `herdr`, so they run on the HTTP
//! connection's own thread, never the UI thread. Only what a new task needs
//! from the window (the active company, its spend, the workspace's
//! repository and connection) is read on the UI thread, through the pump.
use super::{
    Call, Error, NewRoot, Omitted, Seen, Unasked,
    ask::{self, Ask},
    defaults, detail, due, limits_json, summary,
};
use crate::company::Company;
use crate::ledger::{Limits, Store, Task, TaskState};
use crate::orchestrator::OrchestratorView;
use crate::remote::{api::Failure, desk, notices};
use crate::review::{Revision, Scope};
use crate::tasks::{Env, StartRequest};
use chrono::{DateTime, Utc};
use gpui::App;
use herdr_client::{ConnectTarget, protocol::ClientShellSnapshot};
use serde_json::{Map, Value, json};
use std::{
    collections::HashSet,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The most roots `GET /api/tasks` lists, and the most rows in all.
const MAX_ROOTS: usize = 30;
const MAX_ROWS: usize = 300;
/// How often the phone's feed looks for task notices at most.
const SCAN_EVERY: Duration = Duration::from_secs(5);

/// Where the phone asked a new task to start.
#[derive(Debug)]
pub(crate) struct Where {
    host: Option<String>,
    workspace: String,
}

/// What the window knows of where a new task starts.
#[derive(Debug)]
pub(crate) struct Origin {
    company: Arc<Company>,
    repo_key: String,
    spend: Option<f64>,
    target: ConnectTarget,
}

/// What a phone's task call asks of the window, on the UI thread.
pub(crate) enum AppCall {
    /// Opens the worktree clean up dialog of a root on the computer.
    Ask(Ask),
    /// Where a new task starts.
    Origin(Where),
}

/// The window's answer to an [`AppCall`].
pub(crate) enum AppAnswer {
    Asked(Result<(), Unasked>),
    Origin(Box<Origin>),
}

/// Answers `call` on the UI thread.
pub(crate) fn on_app(cx: &mut App, call: AppCall) -> Result<AppAnswer, Failure> {
    match call {
        AppCall::Ask(asked) => Ok(AppAnswer::Asked(ask::tidy(cx, &asked))),
        AppCall::Origin(at) => origin(cx, &at).map(|at| AppAnswer::Origin(Box::new(at))),
    }
}

/// Runs `call`, asking the UI thread through `app` only for a new task's
/// place and to open a dialog on the computer. Blocks.
pub(crate) fn execute(
    call: Call,
    app: &dyn Fn(AppCall) -> Result<AppAnswer, Failure>,
) -> Result<Value, Error> {
    let ledger = ledger()?;
    match call {
        Call::List => list(&ledger),
        Call::Show(id) => show(&ledger, id),
        Call::Changes(id) => changes(&ledger, id),
        Call::Limits {
            id,
            mut was,
            mut new,
            omitted,
        } => {
            keep_profiles(&ledger, id, omitted, &mut was, &mut new)?;
            with_env(&ledger, |env| {
                check_listed(env, &new.allowed_profiles, &was.allowed_profiles)?;
                edit(env, id, &was, &new)
            })
        }
        Call::Message { id, text } => {
            with_env(&ledger, |env| crate::tasks::message(env, id, &text))?;
            Ok(json!({}))
        }
        Call::Pause(id) => {
            with_env(&ledger, |env| crate::tasks::pause(env, id))?;
            Ok(json!({ "paused": true }))
        }
        // Resume starts only tasks inside limits the user confirmed.
        Call::Resume(id) => {
            with_env(&ledger, |env| crate::tasks::resume(env, id))?;
            Ok(json!({ "paused": false }))
        }
        // The phone's confirm sheet is the user's confirmation, and the
        // re-run is placed against the tree's limits (AGENTS.md 2026-12-22).
        Call::Retry(id, profile) => {
            let spawned = with_env(&ledger, |env| crate::tasks::retry(env, id, profile))?;
            Ok(json!(spawned))
        }
        // The phone's confirm sheet is the user's confirmation (AGENTS.md
        // 2026-12-22): the agent's step stops, its worktree is kept.
        Call::Profile(id, profile) => {
            let switched = with_env(&ledger, |env| {
                crate::tasks::switch_profile(env, id, profile)
            })?;
            Ok(json!({
                "id": id,
                "profile": switched.profile,
                "resumed": switched.resumed,
            }))
        }
        Call::Tidy(id) => tidy(&ledger, id, app),
        Call::Approve(id, profile) => {
            let spawned = with_env(&ledger, |env| crate::tasks::approve(env, id, profile))?;
            Ok(json!(spawned))
        }
        Call::Deny(id) => {
            with_env(&ledger, |env| crate::tasks::deny(env, id))?;
            Ok(json!({ "id": id, "state": "denied" }))
        }
        // The phone's confirm sheet is the user's confirmation (the plan).
        Call::Cancel(id) => {
            with_env(&ledger, |env| crate::tasks::cancel(env, id))?;
            Ok(json!({ "id": id, "state": "cancelled" }))
        }
        Call::Start(root) => start(&ledger, *root, &|at| match app(AppCall::Origin(at))? {
            AppAnswer::Origin(origin) => Ok(*origin),
            AppAnswer::Asked(_) => Err(Failure::Unavailable),
        }),
    }
}

fn ledger() -> Result<PathBuf, Error> {
    crate::ledger::global()
        .map(|ledger| ledger.path().to_owned())
        .ok_or(Error::NoLedger)
}

fn list(ledger: &Path) -> Result<Value, Error> {
    let store = Store::open(ledger)?;
    let mut rows = Vec::new();
    let mut listed = Vec::new();
    let mut truncated = false;
    for root in store.roots(MAX_ROOTS)? {
        let tree = store.tasks_of_root(root.id)?;
        if rows.len() + tree.len() > MAX_ROWS {
            truncated = true;
            break;
        }
        rows.extend(tree_rows(&tree, store.is_paused(root.id)?));
        listed.push(root);
    }
    let (trees, profiles) = with_env(ledger, |env| {
        let profiles = profile_names(env.home);
        trees(env, &store, &listed).map(|trees| (trees, profiles))
    })?;
    let mut defaults = defaults(&config());
    defaults["profiles"] = profiles;
    Ok(json!({
        "tasks": rows,
        "trees": trees,
        "truncated": truncated,
        "defaults": defaults,
    }))
}

/// claude-swap's profiles under `home` as the phone's pickers list them:
/// each name and whether it is disabled, never an email or a file's
/// contents. Empty without claude-swap, which hides the pickers.
pub(crate) fn profile_names(home: Option<&Path>) -> Value {
    let profiles = home.map(crate::claude_swap::profiles).unwrap_or_default();
    profiles
        .iter()
        .map(|profile| json!({ "name": profile.name, "disabled": profile.disabled }))
        .collect()
}

/// Gives each side of root `id`'s limits edit that `omitted` names the
/// stored profile list, as an older app sends none: its edit then never
/// widens the list to any.
pub(crate) fn keep_profiles(
    ledger: &Path,
    id: i64,
    omitted: Omitted,
    was: &mut Limits,
    new: &mut Limits,
) -> Result<(), Error> {
    if !omitted.was && !omitted.new {
        return Ok(());
    }
    // No row: the edit's own check refuses a task that is not an open root.
    let stored = Store::open(ledger)?
        .limits(id)?
        .map(|limits| limits.allowed_profiles)
        .unwrap_or_default();
    if omitted.was {
        was.allowed_profiles.clone_from(&stored);
    }
    if omitted.new {
        new.allowed_profiles = stored;
    }
    Ok(())
}

/// Refuses a profile in `names` but not in `known` that claude-swap does
/// not list enabled, so a tree never lists a name no agent can run under.
fn check_listed(env: &Env<'_>, names: &[String], known: &[String]) -> Result<(), Error> {
    let added: Vec<&String> = names.iter().filter(|name| !known.contains(name)).collect();
    if added.is_empty() {
        return Ok(());
    }
    let profiles = env
        .home
        .map(crate::claude_swap::profiles)
        .unwrap_or_default();
    match added.into_iter().find(|name| {
        !profiles
            .iter()
            .any(|profile| profile.name == **name && !profile.disabled)
    }) {
        Some(name) => Err(Error::NoSuchProfile { name: name.clone() }),
        None => Ok(()),
    }
}

/// A tree's list rows: each says whether it was re-run, and the root
/// whether the tree is `paused`. Read from the tree's own rows, no query.
pub(crate) fn tree_rows(tree: &[Task], paused: bool) -> Vec<Value> {
    // A denied re-run never ran, so its task may be re-run again.
    let retried: HashSet<i64> = tree
        .iter()
        .filter(|task| task.state != TaskState::Denied)
        .filter_map(|task| task.retry_of)
        .collect();
    tree.iter()
        .map(|task| {
            let mut row = summary(task);
            row["retried"] = json!(retried.contains(&task.id));
            if task.parent_id.is_none() {
                row["paused"] = json!(paused);
            }
            row
        })
        .collect()
}

/// The gauges of each open root in `roots`, by its id. An ended tree gets
/// none, so a poll reads spend only for trees that still run.
pub(crate) fn trees(env: &Env<'_>, store: &Store, roots: &[Task]) -> Result<Value, Error> {
    let mut trees = Map::new();
    for root in roots.iter().filter(|root| !root.state.is_terminal()) {
        let usage = crate::tasks::usage(env, root.id)?;
        trees.insert(
            root.id.to_string(),
            json!({
                "root": root.id,
                "paused": store.is_paused(root.id)?,
                "limits": store.limits(root.id)?.as_ref().map(limits_json),
                "running": usage.running,
                "total": usage.total,
                "spend_micro_usd": usage.spend_micro_usd,
            }),
        );
    }
    Ok(Value::Object(trees))
}

/// Replaces root `id`'s limits `was` with `new`. Lowering applies to any
/// open root; a raise only to a running one, as the AGENTS.md exception
/// (2026-12-22) lets the phone raise a running tree's limits. A new allowed
/// kind never gets here: the route refuses it.
pub(crate) fn edit(env: &Env<'_>, id: i64, was: &Limits, new: &Limits) -> Result<Value, Error> {
    if new.raises(was) {
        let root = Store::open(env.ledger)?
            .task(id)?
            .ok_or(crate::tasks::Error::NotFound { id })?;
        if root.parent_id.is_some() {
            return Err(crate::tasks::Error::NotRoot { id }.into());
        }
        if root.state != TaskState::Running {
            return Err(Error::NotRunning { id });
        }
    }
    crate::tasks::edit_limits(env, id, was, new)?;
    Ok(json!({}))
}

/// Task `id`'s work since the commit its worktree started from, or since
/// its branch's base without one. Only a task on this computer: Git never
/// runs on another host's path here.
pub(crate) fn changes(ledger: &Path, id: i64) -> Result<Value, Error> {
    let task = Store::open(ledger)?
        .task(id)?
        .ok_or(crate::tasks::Error::NotFound { id })?;
    if task.host.is_some() {
        return Err(Error::OnHost { id });
    }
    let checkout = task
        .worktree
        .filter(|worktree| Path::new(worktree).is_dir())
        .ok_or(Error::NoWorktree { id })?;
    let scope = task
        .base
        .as_deref()
        .and_then(|base| Revision::parse(base).ok())
        .map_or(Scope::Branch, Scope::Against);
    let input = crate::pull_request::Input {
        checkout: Some(checkout),
        repo_key: Some(task.repo),
        branch: task.branch.unwrap_or_default(),
    };
    let changes = crate::review::changes_in(&input, scope).map_err(|source| Error::Changes {
        id,
        source: Box::new(source),
    })?;
    serde_json::to_value(changes).map_err(|_| Failure::Unavailable.into())
}

/// Asks the computer to open root `id`'s worktree clean up dialog, which
/// is where the user confirms; the phone never removes a worktree.
fn tidy(
    ledger: &Path,
    id: i64,
    app: &dyn Fn(AppCall) -> Result<AppAnswer, Failure>,
) -> Result<Value, Error> {
    let root = Store::open(ledger)?
        .task(id)?
        .ok_or(crate::tasks::Error::NotFound { id })?;
    if root.parent_id.is_some() {
        return Err(crate::tasks::Error::NotRoot { id }.into());
    }
    let asked = Ask {
        root: id,
        repo: root.repo,
        workspace: root.workspace,
    };
    match app(AppCall::Ask(asked))? {
        AppAnswer::Asked(asked) => asked?,
        AppAnswer::Origin(_) => return Err(Failure::Unavailable.into()),
    }
    Ok(json!({ "asked": true }))
}

fn show(ledger: &Path, id: i64) -> Result<Value, Error> {
    let store = Store::open(ledger)?;
    let task = store
        .task(id)?
        .ok_or(crate::tasks::Error::NotFound { id })?;
    let children = store.children(id)?;
    let limits = match task.parent_id {
        None => store.limits(id)?,
        Some(_) => None,
    };
    Ok(detail(&task, &children, limits.as_ref()))
}

/// One new task at a time, whichever phone asks.
static STARTING: AtomicBool = AtomicBool::new(false);

struct Starting;

impl Drop for Starting {
    fn drop(&mut self) {
        STARTING.store(false, Ordering::Release);
    }
}

fn start(
    ledger: &Path,
    root: NewRoot,
    origin: &dyn Fn(Where) -> Result<Origin, Failure>,
) -> Result<Value, Error> {
    if STARTING.swap(true, Ordering::AcqRel) {
        return Err(Error::Starting);
    }
    let _starting = Starting;
    let NewRoot {
        agent,
        goal,
        host,
        limits,
        profile,
        workspace,
    } = root;
    let Origin {
        company,
        repo_key,
        spend,
        target,
    } = origin(Where {
        host,
        workspace: workspace.clone(),
    })?;
    let target = start_target(&target, |name| std::env::var_os(name))?;
    let request = StartRequest {
        company,
        effort: agent.effort,
        goal,
        kind: agent.kind,
        limits,
        model: agent.model,
        profile,
        repo_key,
        // As a fan-out: a company rule that names only a remote URL does
        // not match, so the policy refuses rather than allows.
        repo_remote: None,
        spend,
        target,
        workspace_id: workspace,
    };
    let started = with_env(ledger, |env| {
        check_listed(env, &request.limits.allowed_profiles, &[])?;
        crate::tasks::start(env, &request).map_err(Error::from)
    })?;
    Ok(json!(started))
}

/// Where a root the phone starts runs and is recorded: `target` pinned as
/// the desktop dialog and `ofa task spawn` pin it, so the supervisor's
/// spawns and reports find the session its root names. `var` reads the
/// app's environment; a session tasks cannot run on is refused.
pub(crate) fn start_target(
    target: &ConnectTarget,
    var: impl Fn(&str) -> Option<OsString>,
) -> Result<ConnectTarget, Error> {
    OrchestratorView::pin_task_target(target, var)
        .ok_or(Error::Engine(crate::tasks::Error::UnsupportedTarget))
}

/// Reads, on the UI thread, where the phone's new task starts: the
/// connection holding workspace `at.workspace` (on device `at.host` when
/// named), which must be a Git checkout.
pub(crate) fn origin(cx: &mut App, at: &Where) -> Result<Origin, Failure> {
    let company = crate::company::active(cx);
    let spend = crate::company::spend(&company, cx);
    let (target, repo_key) = desk::with_window(cx, |view, _, _| {
        let holds = |snapshot: &ClientShellSnapshot| repo_of(snapshot, &at.workspace).is_some();
        let index = desk::endpoint_for(view, at.host.as_deref(), desk::Repeated::Refuse, holds)?;
        let live = if index == view.selected_endpoint {
            &view.live
        } else {
            &view.endpoints[index].live
        };
        let repo_key = live
            .snapshot
            .as_deref()
            .and_then(|snapshot| repo_of(snapshot, &at.workspace))
            .ok_or(Failure::Unavailable)?;
        Ok((view.endpoints[index].connection.target.clone(), repo_key))
    })?;
    Ok(Origin {
        company,
        repo_key,
        spend,
        target,
    })
}

/// The Git common directory of workspace `id`, when it is a checkout.
fn repo_of(snapshot: &ClientShellSnapshot, id: &str) -> Option<String> {
    snapshot
        .workspaces
        .iter()
        .find(|workspace| workspace.workspace_id == id)?
        .worktree
        .as_ref()
        .map(|tree| tree.key.clone())
}

fn config() -> crate::config::Tasks {
    crate::config::Config::load_startup()
        .map(|config| config.tasks)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "Cannot read the config for the phone's tasks; using defaults");
            crate::config::Tasks::default()
        })
}

/// Runs `run` with the environment the task watcher's worker gives the
/// engine (`tasks::worker`, whose builder is private to it).
fn with_env<T>(ledger: &Path, run: impl FnOnce(&Env<'_>) -> T) -> T {
    let config = config();
    let home = crate::config::home().ok();
    let connect = |target: &ConnectTarget| {
        crate::teleport::host_for(target)
            .inspect_err(|error| tracing::warn!(%error, "A phone's task cannot reach its host"))
            .ok()
    };
    run(&Env {
        cancelled: &AtomicBool::new(false),
        config: &config,
        connect: &connect,
        guard: &crate::guard::install_for_dispatch,
        home: home.as_deref(),
        ledger,
        policy_home: home.as_deref(),
    })
}

/// When remote control started: roots that ended before it are not news.
static SINCE: OnceLock<DateTime<Utc>> = OnceLock::new();
/// When the last scan ran, and what it told.
static SCANNED: LazyLock<Mutex<(Option<Instant>, Seen)>> = LazyLock::new(Mutex::default);

/// Notes when remote control started serving, once per process.
pub(crate) fn arm() {
    SINCE.get_or_init(Utc::now);
}

/// Adds task notices to the phone's feed: a task waiting for approval and
/// a root that ended, at most every [`SCAN_EVERY`]. Only where the
/// terminal is on, which every task route needs; a no-op without a ledger.
pub(crate) fn scan(allow_terminal: bool) {
    let (Some(ledger), true) = (crate::ledger::global(), allow_terminal) else {
        return;
    };
    let now = Instant::now();
    let mut scanned = SCANNED.lock().unwrap_or_else(PoisonError::into_inner);
    if scanned
        .0
        .is_some_and(|at| now.duration_since(at) < SCAN_EVERY)
    {
        return;
    }
    scanned.0 = Some(now);
    let since = *SINCE.get_or_init(Utc::now);
    let read = Store::open(ledger.path()).and_then(|store| {
        let mut tasks = store.open_tasks()?;
        tasks.extend(store.roots(MAX_ROOTS)?);
        Ok(tasks)
    });
    let tasks = match read {
        Ok(tasks) => tasks,
        Err(error) => {
            tracing::warn!(%error, "Cannot read tasks for the phone's notices");
            return;
        }
    };
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        });
    for notice in due(&tasks, since, &mut scanned.1) {
        notices::record_task(&notice, now, unix);
    }
}
