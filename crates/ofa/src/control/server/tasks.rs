//! `task`: the agent dispatch hub's commands. `start` and `cancel` open the
//! app's own dialogs, which the user confirms. `spawn` and `report` act for
//! the task whose agent runs in the caller's pane, found on the caller's own
//! Herdr session: they block on the ledger, Git and `herdr`, so they run on
//! a thread of their own and the request waits for them, parked. `wait`
//! polls the ledger on such a thread too.
use super::{Watches, claude::pane_of, main_windows, socket, work::find};
use crate::{
    HerdrWindow,
    config::Tasks,
    control::protocol::{
        Call, Caller, ErrorCode, Response,
        tasks::{Ended, LimitsDraft, Reply, StartDraft, TaskOp, polled_seconds},
    },
    ledger::{Limits, MAX_TEXT_BYTES},
    orchestrator::{OrchestratorView, TaskStartPrefill},
    tasks::{self, Env, ReportRequest, SpawnRequest},
    teleport::AgentKind,
};
use gpui::{App, Context, Window};
use herdr_client::ConnectTarget;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, atomic::AtomicBool},
    time::{Duration, Instant},
};

/// How often `wait` reads the ledger for sub-tasks that ended.
const WAIT_POLL: Duration = Duration::from_secs(1);
/// How long `cancel` and `open ID` wait for the Tasks view to read the
/// task: within the socket's answer timeout, as the requests ask for no
/// wait of their own.
const CANCEL_WAIT: Duration = Duration::from_secs(5);

#[cfg(test)]
mod tests;

pub(super) fn serve(
    call: Call<TaskOp>,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let Call { caller, op } = call;
    let wait = Duration::from_secs(op.wait_seconds());
    match op {
        TaskOp::Cancel { id } => through_view(
            &caller,
            incoming,
            watches,
            (
                "The orchestrator tab closed",
                "OFA did not read the task in time; its confirm may still open in the \
                 orchestrator, and nothing is cancelled unless the user confirms it there",
            ),
            cx,
            |view, caller, answer, window, cx| ask_cancel(view, caller, id, answer, window, cx),
        ),
        TaskOp::Open { id } => through_view(
            &caller,
            incoming,
            watches,
            (
                "The Tasks tab closed",
                "OFA did not read the task in time; the Tasks tab is open",
            ),
            cx,
            |view, caller, answer, window, cx| open_tasks(view, caller, id, answer, window, cx),
        ),
        TaskOp::Report {
            allow_dirty,
            cancel_children,
            status,
            text,
        } => {
            let request = ReportRequest {
                allow_dirty,
                cancel_children,
                status,
                text,
            };
            act(&caller, wait, incoming, watches, cx, move |env, who, _| {
                tasks::report(env, who, &request).map(|reported| Reply::Reported(reported.into()))
            });
        }
        TaskOp::Spawn {
            after,
            effort,
            kind,
            model,
            profile,
            prompt,
            role,
        } => {
            let request = SpawnRequest {
                after,
                effort,
                kind,
                model,
                profile,
                prompt,
                role,
            };
            act(&caller, wait, incoming, watches, cx, move |env, who, _| {
                tasks::spawn(env, who, &request)
                    .map(|spawned| Reply::Spawned(Box::new(spawned.into())))
            });
        }
        TaskOp::Start(draft) => {
            let asking = caller.clone();
            super::tabs::open_there(
                &caller,
                incoming,
                watches,
                cx,
                |_| true,
                move |view, _, window, cx| start(view, &asking, &draft, window, cx),
            );
        }
        TaskOp::Wait { id, wait_seconds } => {
            let poll = Duration::from_secs(polled_seconds(wait_seconds));
            act(
                &caller,
                wait,
                incoming,
                watches,
                cx,
                move |env, who, listening| wait_for(env, who, id, poll, listening),
            );
        }
    }
}

/// Takes the notices of the caller's sub-tasks that ended, or of sub-task
/// `id`, polling until one is there or `poll` passes. Empty when none ended
/// in time, or when the caller stopped waiting.
fn wait_for(
    env: &Env<'_>,
    who: &tasks::Caller,
    id: Option<i64>,
    poll: Duration,
    listening: &dyn Fn() -> bool,
) -> tasks::Result<Reply> {
    let until = Instant::now() + poll;
    loop {
        let taken = who.take_notices(env, id, listening)?;
        if !taken.is_empty() || !listening() || Instant::now() >= until {
            return Ok(Reply::Ended(Ended {
                tasks: taken.iter().map(Into::into).collect(),
            }));
        }
        std::thread::sleep(WAIT_POLL.min(until.saturating_duration_since(Instant::now())));
    }
}

/// Opens the orchestrator of the caller's workspace and asks it to confirm
/// cancelling task `id`, which stops its agent and its open sub-tasks'.
/// `answer` gets the response once the orchestrator has read the task:
/// `Asked` when the confirm opened. Nothing is cancelled until the user
/// confirms there.
fn ask_cancel(
    view: &mut HerdrWindow,
    caller: &Caller,
    id: i64,
    answer: Arc<Mutex<Option<Response>>>,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Result<(), Response> {
    if id <= 0 {
        return Err(invalid("Not a task id"));
    }
    if crate::ledger::global().is_none() {
        return Err(Response::error(
            ErrorCode::Failed,
            "OFA runs without its ledger, which tasks live in",
        ));
    }
    let (workspace_id, checkout) = {
        let workspace = find(view, caller)?.workspace;
        if workspace.worktree.is_none() {
            return Err(Response::error(
                ErrorCode::NotFound,
                "Your workspace is not in a Git repository, so it has no orchestrator",
            ));
        }
        (
            workspace.workspace_id.clone(),
            workspace.new_workspace_cwd.clone(),
        )
    };
    let orchestrator = view
        .open_orchestrator_in(workspace_id, Some(checkout), window, cx)
        .and_then(|tab| view.orchestrators.get(&tab))
        .map(|tab| tab.view.clone())
        .ok_or_else(|| {
            Response::error(
                ErrorCode::Failed,
                "Could not open the orchestrator; the window says why",
            )
        })?;
    if orchestrator.read(cx).has_dialog() {
        return Err(Response::error(
            ErrorCode::WindowBusy,
            "A dialog is open in the orchestrator; close it first",
        ));
    }
    orchestrator.update(cx, |orchestrator, cx| {
        orchestrator.ask_cancel_task_by_id(
            id,
            move |asked| {
                *answer.lock().unwrap_or_else(PoisonError::into_inner) = Some(match asked {
                    Ok(()) => Response::Task {
                        reply: Reply::Asked,
                    },
                    Err(error) => refusal(&error),
                });
            },
            cx,
        );
    });
    Ok(())
}

/// Runs `act` in the caller's window, which hands the Tasks view a slot
/// for its answer, then answers with what the view puts there once it read
/// the task: `closed` when the view dropped the slot unanswered, `expired`
/// after [`CANCEL_WAIT`]. A refusal from `act` answers at once.
fn through_view(
    caller: &Caller,
    incoming: socket::Incoming,
    watches: &mut Watches,
    (closed, expired): (&'static str, &'static str),
    cx: &mut App,
    act: impl FnOnce(
        &mut HerdrWindow,
        &Caller,
        Arc<Mutex<Option<Response>>>,
        &mut Window,
        &mut Context<HerdrWindow>,
    ) -> Result<(), Response>,
) {
    let slot: Arc<Mutex<Option<Response>>> = Arc::default();
    let answer = slot.clone();
    let mut handed = false;
    let response = super::in_free_window(caller, cx, |view, window, cx| {
        match act(view, caller, answer, window, cx) {
            Ok(()) => {
                handed = true;
                Response::Task {
                    reply: Reply::Asked,
                }
            }
            Err(refused) => refused,
        }
    });
    if !handed {
        return incoming.respond(response);
    }
    watches.add(
        incoming,
        CANCEL_WAIT,
        move |_| {
            let answered = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
            // The view closed and dropped its answer.
            answered.or_else(|| {
                (Arc::strong_count(&slot) == 1).then(|| Response::error(ErrorCode::Failed, closed))
            })
        },
        Response::error(ErrorCode::Timeout, expired),
        cx,
    );
}

/// Opens, or brings forward, the Tasks tab of the caller's workspace and,
/// with `id`, shows that task there. `answer` gets the tab once it is open
/// and the task, if any, was read: `NotFound` for an unknown id. It only
/// shows, so neither a dialog in the tab nor the caller's pane matters.
fn open_tasks(
    view: &mut HerdrWindow,
    caller: &Caller,
    id: Option<i64>,
    answer: Arc<Mutex<Option<Response>>>,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Result<(), Response> {
    if id.is_some_and(|id| id <= 0) {
        return Err(invalid("Not a task id"));
    }
    let (workspace_id, checkout) = {
        let workspace = find(view, caller)?.workspace;
        if workspace.worktree.is_none() {
            return Err(Response::error(
                ErrorCode::NotFound,
                "Your workspace is not in a Git repository, so it has no Tasks tab",
            ));
        }
        (
            workspace.workspace_id.clone(),
            workspace.new_workspace_cwd.clone(),
        )
    };
    let failed = || {
        Response::error(
            ErrorCode::Failed,
            "Could not open the Tasks tab; the window says why",
        )
    };
    let tab = view
        .open_tasks_tab_in(workspace_id.clone(), Some(checkout), window, cx)
        .ok_or_else(failed)?;
    let opened = Response::Tab {
        reply: crate::control::protocol::tabs::Reply::Opened {
            id: tab.into(),
            workspace: workspace_id,
        },
    };
    let Some(id) = id else {
        *answer.lock().unwrap_or_else(PoisonError::into_inner) = Some(opened);
        return Ok(());
    };
    let tasks = view
        .orchestrators
        .get(&tab)
        .map(|tab| tab.view.clone())
        .ok_or_else(failed)?;
    tasks.update(cx, |tasks, cx| {
        tasks.show_task_by_id(
            id,
            move |shown| {
                *answer.lock().unwrap_or_else(PoisonError::into_inner) = Some(match shown {
                    Ok(()) => opened,
                    Err(error) => refusal(&error),
                });
            },
            cx,
        );
    });
    Ok(())
}

/// Opens the new-task dialog, filled from `draft`, in the orchestrator of
/// the caller's workspace, or of the workspace of `draft.repo` on the
/// caller's session. Nothing starts until the user confirms it there.
fn start(
    view: &mut HerdrWindow,
    caller: &Caller,
    draft: &StartDraft,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let filled = match prefill(draft, &view.config.tasks) {
        Ok(filled) => filled,
        Err(refused) => return refused,
    };
    let (workspace_id, checkout) = {
        let found = match find(view, caller) {
            Ok(found) => found,
            Err(refused) => return refused,
        };
        let workspace = match &draft.repo {
            None => Some(found.workspace),
            Some(repo) => found.snapshot.workspaces.iter().find(|workspace| {
                workspace
                    .worktree
                    .as_ref()
                    .is_some_and(|tree| &tree.key == repo)
            }),
        };
        let Some(workspace) = workspace.filter(|workspace| workspace.worktree.is_some()) else {
            return Response::error(
                ErrorCode::NotFound,
                "No workspace of that Git repository is open on your Herdr session",
            );
        };
        let target = &view.endpoints[found.index].connection.target;
        if OrchestratorView::pin_task_target(target, |name| std::env::var_os(name)).is_none() {
            return unreachable_session();
        }
        (
            workspace.workspace_id.clone(),
            workspace.new_workspace_cwd.clone(),
        )
    };
    let Some(tab) = view.open_orchestrator_in(workspace_id, Some(checkout), window, cx) else {
        return Response::error(
            ErrorCode::Failed,
            "Could not open the orchestrator; the window says why",
        );
    };
    let Some(orchestrator) = view.orchestrators.get(&tab) else {
        return Response::error(ErrorCode::Failed, "The orchestrator tab closed");
    };
    let orchestrator = orchestrator.view.clone();
    // Replacing an open dialog would have the user confirm a goal and
    // limits they did not read.
    if orchestrator.read(cx).has_dialog() {
        return Response::error(
            ErrorCode::WindowBusy,
            "A dialog is open in the orchestrator; close it first",
        );
    }
    orchestrator.update(cx, |orchestrator, cx| {
        orchestrator.open_task_start(filled, cx)
    });
    Response::Task {
        reply: Reply::Asked,
    }
}

/// What the dialog is filled with: the checked goal, the supervisor (the
/// role table's `plan` without a kind) and the limits `draft` names; the
/// rest it takes from `[tasks]` itself. The dialog sets no effort.
fn prefill(draft: &StartDraft, config: &Tasks) -> Result<TaskStartPrefill, Response> {
    if draft.effort.is_some() {
        return Err(invalid(
            "The start dialog sets no effort; leave out --effort",
        ));
    }
    let (agent, goal, limits) = check(draft, config)?;
    let profile = profile(draft.profile.as_deref())?;
    let given = &draft.limits;
    Ok(TaskStartPrefill {
        allowed_profiles: given
            .allowed_profiles
            .is_some()
            .then(|| limits.allowed_profiles.clone()),
        allowed_kinds: given.allowed_kinds.is_some().then(|| {
            limits
                .allowed_kinds
                .iter()
                .filter_map(|kind| AgentKind::parse(kind))
                .collect()
        }),
        budget_micro_usd: given.budget_micro_usd.and(limits.budget_micro_usd),
        goal,
        kind: Some(agent.kind),
        max_depth: given.max_depth.map(|_| limits.max_depth),
        max_running: given.max_running.map(|_| limits.max_running),
        max_total: given.max_total.map(|_| limits.max_total),
        model: agent.model,
        profile,
    })
}

/// The goal, supervisor and limits of `draft` over `config`'s defaults, or
/// why the dialog would refuse them. Without a kind the supervisor is the
/// role table's `plan`.
fn check(draft: &StartDraft, config: &Tasks) -> Result<(tasks::Agent, String, Limits), Response> {
    let goal = draft.goal.trim();
    if goal.is_empty() {
        return Err(invalid("Write the task's goal"));
    }
    if goal.len() > MAX_TEXT_BYTES {
        return Err(invalid(format!(
            "The goal is {} bytes; at most {MAX_TEXT_BYTES} are kept",
            goal.len()
        )));
    }
    let agent = tasks::resolve(
        &config.roles(),
        draft.kind.is_none().then_some("plan"),
        draft.kind.as_deref(),
        draft.model.as_deref(),
        draft.effort.as_deref(),
    )
    .map_err(|error| refusal(&error))?;
    let limits = limits(&draft.limits, tasks::default_limits(config))?;
    Ok((agent, goal.to_owned(), limits))
}

/// The supervisor's profile `draft` names: `auto`, or a name claude-swap
/// could list. Whether claude-swap lists it is checked when the user
/// confirms the dialog.
fn profile(given: Option<&str>) -> Result<Option<tasks::ProfilePick>, Response> {
    match given {
        None => Ok(None),
        Some("auto") => Ok(Some(tasks::ProfilePick::Auto)),
        Some(name) => profile_name(name).map(|name| Some(tasks::ProfilePick::Named(name))),
    }
}

/// A claude-swap profile name, as the ledger stores one.
fn profile_name(name: &str) -> Result<String, Response> {
    if crate::company::valid_name(name) {
        Ok(name.to_owned())
    } else {
        Err(invalid(format!("Not a claude-swap profile name: {name:?}")))
    }
}

/// `draft` over `limits`, each checked as `[tasks]` checks its own.
fn limits(draft: &LimitsDraft, mut limits: Limits) -> Result<Limits, Response> {
    for (name, value, into) in [
        ("max_depth", draft.max_depth, &mut limits.max_depth),
        ("max_running", draft.max_running, &mut limits.max_running),
        ("max_total", draft.max_total, &mut limits.max_total),
    ] {
        match value {
            Some(0) => return Err(invalid(format!("The {name} limit must be at least 1"))),
            Some(value) => *into = value,
            None => {}
        }
    }
    if let Some(kinds) = &draft.allowed_kinds {
        let mut parsed = kinds
            .iter()
            .map(|kind| {
                Tasks::parse_kind(kind)
                    .map(|kind| kind.name().to_owned())
                    .ok_or_else(|| invalid(format!("Unknown agent kind {kind:?}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        parsed.sort();
        parsed.dedup();
        limits.allowed_kinds = parsed;
    }
    // Empty allows any enabled profile; how many the ledger checks.
    if let Some(names) = &draft.allowed_profiles {
        let mut parsed = names
            .iter()
            .map(|name| profile_name(name))
            .collect::<Result<Vec<_>, _>>()?;
        parsed.sort();
        parsed.dedup();
        limits.allowed_profiles = parsed;
    }
    if let Some(budget) = draft.budget_micro_usd {
        if budget <= 0 {
            return Err(invalid("The budget must be more than zero"));
        }
        limits.budget_micro_usd = Some(budget);
    }
    Ok(limits)
}

/// Runs `run` for the task whose agent runs in the caller's pane, on a
/// thread of its own, and answers once it returns or `wait` passes. A launch
/// the caller stops waiting for still finishes, so the ledger and the panes
/// agree; `ofa task list` shows where it landed. `run` is told whether the
/// request still waits for it: false once it was answered, expired, or its
/// caller left, as the parked request then drops its end of the slot.
fn act(
    caller: &Caller,
    wait: Duration,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
    run: impl FnOnce(&Env<'_>, &tasks::Caller, &dyn Fn() -> bool) -> tasks::Result<Reply>
    + Send
    + 'static,
) {
    let (who, config) = match identify(caller, cx) {
        Ok(found) => found,
        Err(refused) => return incoming.respond(refused),
    };
    let Some(ledger) = crate::ledger::global().map(|ledger| ledger.path().to_owned()) else {
        return incoming.respond(Response::error(
            ErrorCode::Failed,
            "OFA runs without its ledger, which tasks live in",
        ));
    };
    let slot: Arc<Mutex<Option<Response>>> = Arc::default();
    let done = slot.clone();
    let spawned = std::thread::Builder::new()
        .name("ofa-task-command".into())
        .spawn(move || {
            let listening = || Arc::strong_count(&done) > 1;
            let response = match with_env(&ledger, &config, |env| run(env, &who, &listening)) {
                Ok(reply) => Response::Task { reply },
                Err(error) => refusal(&error),
            };
            *done.lock().unwrap_or_else(PoisonError::into_inner) = Some(response);
        });
    if let Err(error) = spawned {
        return incoming.respond(Response::error(
            ErrorCode::Failed,
            format!("Could not start a thread for the task: {error}"),
        ));
    }
    watches.add(
        incoming,
        wait,
        move |_| slot.lock().unwrap_or_else(PoisonError::into_inner).take(),
        Response::error(
            ErrorCode::Timeout,
            "OFA did not answer in time; `ofa task list` shows where the task stands",
        ),
        cx,
    );
}

/// The task engine's environment for one command: `config`, this user's
/// home, and a cancel flag nothing sets, as the watcher's launches get.
fn with_env<T>(ledger: &Path, config: &Tasks, run: impl FnOnce(&Env<'_>) -> T) -> T {
    let cancelled = AtomicBool::new(false);
    let home = crate::config::home().ok();
    let connect = |target: &ConnectTarget| {
        crate::teleport::host_for(target)
            .inspect_err(|error| tracing::warn!(%error, "A task command cannot reach its host"))
            .ok()
    };
    run(&Env {
        cancelled: &cancelled,
        config,
        connect: &connect,
        guard: &crate::guard::install_for_dispatch,
        home: home.as_deref(),
        ledger,
        policy_home: home.as_deref(),
    })
}

/// The pane a task command came from, on the Herdr session the caller's
/// daemon socket names, with that window's `[tasks]` config. Only a window
/// showing the caller's own daemon counts: a pane id of another session
/// would name another task.
fn identify(caller: &Caller, cx: &App) -> Result<(tasks::Caller, Tasks), Response> {
    let pane = pane_of(None, caller)?;
    let daemon = caller
        .daemon_socket
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| invalid("Run `ofa task` in the Herdr pane of a task's agent"))?;
    let found = main_windows(cx)
        .into_iter()
        .filter(|handle| {
            caller
                .window
                .is_none_or(|id| handle.window_id().as_u64() == id)
        })
        .find_map(|handle| {
            handle
                .read_with(cx, |view, _| {
                    view.endpoints
                        .iter()
                        .find(|endpoint| {
                            endpoint.connection.target.socket_path().ok().as_deref()
                                == Some(daemon.as_path())
                        })
                        .map(|endpoint| {
                            (
                                endpoint.connection.target.clone(),
                                view.config.tasks.clone(),
                            )
                        })
                })
                .ok()
                .flatten()
        });
    let (target, config) = found.ok_or_else(|| {
        Response::error(
            ErrorCode::WorkspaceNotFound,
            "No OFA window shows your Herdr session",
        )
    })?;
    let target = OrchestratorView::pin_task_target(&target, |name| std::env::var_os(name))
        .ok_or_else(unreachable_session)?;
    let (host, session) = crate::orchestrator::place(&target);
    Ok((
        tasks::Caller {
            host,
            pane,
            session,
        },
        config,
    ))
}

fn unreachable_session() -> Response {
    Response::error(
        ErrorCode::Unsupported,
        "Tasks run on a local or SSH Herdr session that OFA started outside Herdr; this one is a \
         development session, a socket, or one OFA's own environment points elsewhere",
    )
}

fn invalid(message: impl Into<String>) -> Response {
    Response::error(ErrorCode::InvalidRequest, message)
}

/// The answer for an engine refusal or failure: its message and causes,
/// coded by what went wrong.
fn refusal(error: &tasks::Error) -> Response {
    use tasks::Error as E;
    let code = match error {
        E::Effort(_)
        | E::InvalidModel(_)
        | E::InvalidRole(_)
        | E::Kind(_)
        | E::MessageEmpty
        | E::MessageTooLong { .. }
        | E::NoAgent
        | E::ProfileDisabled { .. }
        | E::ReportTooLarge { .. }
        | E::Role { .. }
        | E::SameProfile { .. }
        | E::UnknownProfile { .. }
        | E::UnknownRole(_)
        | E::ZeroLimit { .. } => ErrorCode::InvalidRequest,
        E::NotFound { .. } | E::NotTaskPane { .. } => ErrorCode::NotFound,
        E::NotClaude { .. } | E::OnHost { .. } | E::UnsupportedHost | E::UnsupportedTarget => {
            ErrorCode::Unsupported
        }
        E::SwitchInProgress { .. } => ErrorCode::Busy,
        E::DialogOpen => ErrorCode::WindowBusy,
        _ => ErrorCode::Failed,
    };
    let mut message = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    Response::error(code, message)
}
