//! The bodies of the phone API's calls on the app side: each asks the UI
//! thread through [`AppBackend`] and does any blocking work here, on the
//! HTTP thread, off it.
use super::{ANSWER_GRACE, ANSWER_WITHIN, Answer, AppBackend, Op, auto_run};
use crate::remote::tab_rename::Renamed;
use crate::{
    agent_prompt::{Choose, Prompt},
    cleanup::{PhoneRequest, ScanRef},
    housekeeping::{
        run::RunId,
        state::{self, SkipReason},
    },
    i18n::tr,
    navigation::OwnedNavigationTarget,
    pull_request::MergeMethod,
    remote::{
        api::{ClaudeAnswer, ClaudeCall, ClaudeFailure, Failure},
        chat::{self, ChatFeed},
        cleanup, cleanup_auto, devloop,
        last_reply::{self, LastReply},
        pane_attach::{Attachable, pane_get},
        phone_profiles::{self, Target},
        pr, tasks,
        terminal::{Input, Screen},
    },
};
use serde_json::Value;
use std::time::Instant;

/// Each local Claude agent with its claude-swap profile, when one is
/// already held (the overview resolves the focused agent's).
pub(super) fn agents(app: &AppBackend) -> Result<Value, Failure> {
    let (mut agents, targets) = app.panes(Op::Agents)?;
    // Only those held: resolving here would hold up the live feed.
    let found = phone_profiles::lock(&app.profiles).known(&targets);
    phone_profiles::mark_agents(&mut agents, &targets, &found);
    Ok(agents)
}

pub(super) fn decide(app: &AppBackend, ids: &[i64], approve: bool) -> Result<Value, Failure> {
    app.json(Op::Decide {
        ids: ids.to_vec(),
        approve,
    })
}

/// The overview, with claude-swap's profiles and the focused agent's
/// read here on the HTTP thread: they are files, which the UI thread
/// must not wait on.
pub(super) fn overview(app: &AppBackend) -> Result<Value, Failure> {
    let (mut overview, targets) = app.panes(Op::Overview)?;
    let focused = |target: &Target| target.focused;
    let resolve = phone_profiles::resolve;
    phone_profiles::refresh(
        &app.profiles,
        &targets,
        focused,
        resolve,
        phone_profiles::BUDGET,
    );
    let mut cache = phone_profiles::lock(&app.profiles);
    overview["profiles"] = cache.list(Instant::now());
    overview["pane_profile"] = cache.focused(&targets);
    Ok(overview)
}

pub(super) fn screen(
    app: &AppBackend,
    known: Option<&str>,
    pane_only: bool,
) -> Result<Option<Screen>, Failure> {
    let known = known.map(str::to_owned);
    match app.call(Op::Screen { known, pane_only })? {
        Answer::Screen(screen) => Ok(screen),
        _ => Err(Failure::Unavailable),
    }
}

pub(super) fn type_all_on(
    app: &AppBackend,
    inputs: Vec<Input>,
    pane: Option<String>,
    host: Option<&str>,
) -> Result<Value, Failure> {
    app.json(Op::TypeIn {
        host: host.map(str::to_owned),
        inputs,
        pane,
    })
}

pub(super) fn focus_on(
    app: &AppBackend,
    target: OwnedNavigationTarget,
    host: Option<&str>,
) -> Result<Value, Failure> {
    app.json(Op::Focus {
        host: host.map(str::to_owned),
        target,
    })
}

pub(super) fn create_tab(app: &AppBackend, name: Option<&str>) -> Result<Value, Failure> {
    app.json(Op::CreateTab {
        name: name.map(str::to_owned),
    })
}

pub(super) fn cleanup_remove(
    app: &AppBackend,
    request: PhoneRequest,
) -> Result<u64, cleanup::Error> {
    match app.call(Op::CleanupRemove(request))? {
        Answer::Started(started) => Ok(started?),
        _ => Err(Failure::Unavailable.into()),
    }
}

pub(super) fn cleanup_cancel(app: &AppBackend, scan: ScanRef) -> Result<(), cleanup::Error> {
    match app.call(Op::CleanupCancel(scan))? {
        Answer::Cancelled(cancelled) => Ok(cancelled?),
        _ => Err(Failure::Unavailable.into()),
    }
}

pub(super) fn cleanup_ai_pick(app: &AppBackend) -> Result<Value, cleanup::Error> {
    let Answer::AiCandidates(candidates) = app.call(Op::CleanupAiCandidates)? else {
        return Err(Failure::Unavailable.into());
    };
    let (candidates, model) = candidates?;
    Ok(cleanup::run_ai_pick(candidates, model))
}

pub(super) fn cleanup_auto_config() -> Result<crate::config::Cleanup, Failure> {
    crate::config::Config::load()
        .map(|config| config.cleanup)
        .map_err(|error| {
            tracing::warn!(%error, "Phone: the clean up config could not be read");
            Failure::Unavailable
        })
}

pub(super) fn cleanup_auto_read() -> Result<state::Read, Failure> {
    state::read().map_err(|error| {
        tracing::warn!(%error, "Phone: the clean up state could not be read");
        Failure::Unavailable
    })
}

pub(super) fn cleanup_auto_update(
    change: &mut dyn FnMut(&mut state::State),
) -> cleanup_auto::Saved {
    state::update(change).map_err(|error| cleanup_auto::Error::Save(Box::new(error)))
}

pub(super) fn cleanup_auto_write(change: crate::config::AutoChange) -> cleanup_auto::Saved {
    let written = match change.value() {
        Some(value) => crate::config::Config::set_key(change.key(), value),
        None => crate::config::Config::unset_key(change.key()).map(drop),
    };
    written.map_err(|error| cleanup_auto::Error::Save(Box::new(error)))
}

pub(super) fn cleanup_auto_run(
    app: &AppBackend,
    device: &str,
) -> Result<Result<RunId, SkipReason>, Failure> {
    // This process's own run holds the lock too; say that first.
    if crate::housekeeping::run::active().is_some() {
        return Ok(Err(SkipReason::Busy));
    }
    let taken = state::path()
        .and_then(|path| crate::housekeeping::lock::try_run_lock(&path).map(|lock| (path, lock)));
    let (path, lock) = taken.map_err(|error| {
        tracing::warn!(%error, "Phone: the clean up run lock could not be taken");
        Failure::Unavailable
    })?;
    let Some(lock) = lock else {
        return Ok(Err(SkipReason::OtherProcess));
    };
    let sent = app.send(Op::AutoCleanupRun(device.to_owned()))?;
    let stamp = move || {
        let stamped = crate::housekeeping::schedule::attempted_at(
            &path,
            crate::housekeeping::JobKind::Files,
            chrono::Utc::now(),
        );
        if let Err(error) = stamped {
            tracing::warn!(%error, "Phone: the clean up attempt was not stamped");
        }
    };
    auto_run::settle(
        lock,
        sent,
        ANSWER_WITHIN + ANSWER_GRACE,
        stamp,
        |lock, started| {
            crate::housekeeping::schedule::hold_until_ended(lock, started);
        },
    )
}

pub(super) fn cleanup_junk_write(change: crate::config::JunkChange) -> cleanup_auto::Saved {
    let written = match change.value() {
        Some(value) => crate::config::Config::set_key(change.key(), value),
        None => crate::config::Config::unset_key(change.key()).map(drop),
    };
    written.map_err(|error| cleanup_auto::Error::Save(Box::new(error)))
}

/// A phone's junk run now, under the run lock as the schedule's is: the
/// lock stays held until the run's thread ends.
pub(super) fn cleanup_junk_run(
    app: &AppBackend,
    device: &str,
) -> Result<Result<(), SkipReason>, Failure> {
    if crate::housekeeping::run::active().is_some() || junk_running() {
        return Ok(Err(SkipReason::Busy));
    }
    let taken = state::path()
        .and_then(|path| crate::housekeeping::lock::try_run_lock(&path).map(|lock| (path, lock)));
    let (path, lock) = taken.map_err(|error| {
        tracing::warn!(%error, "Phone: the junk clean up run lock could not be taken");
        Failure::Unavailable
    })?;
    let Some(lock) = lock else {
        return Ok(Err(SkipReason::OtherProcess));
    };
    let sent = app.send(Op::JunkCleanupRun(device.to_owned()))?;
    let stamp = move || {
        let stamped = crate::housekeeping::schedule::attempted_at(
            &path,
            crate::housekeeping::JobKind::Processes,
            chrono::Utc::now(),
        );
        if let Err(error) = stamped {
            tracing::warn!(%error, "Phone: the junk clean up attempt was not stamped");
        }
    };
    auto_run::settle_junk(
        lock,
        sent,
        ANSWER_WITHIN + ANSWER_GRACE,
        stamp,
        |lock, started| {
            crate::housekeeping::schedule::hold_until_ended(lock, started);
        },
    )
}

#[cfg(target_os = "linux")]
fn junk_running() -> bool {
    crate::window::junk_running()
}

// Another platform never runs one.
#[cfg(not(target_os = "linux"))]
fn junk_running() -> bool {
    false
}

pub(super) fn cleanup_auto_cancel(app: &AppBackend, run: RunId) -> Result<bool, Failure> {
    match app.call(Op::AutoCleanupCancel(run))? {
        Answer::AutoCancelled(cancelled) => Ok(cancelled),
        _ => Err(Failure::Unavailable),
    }
}

pub(super) fn peek_targets(
    app: &AppBackend,
    entries: &[crate::remote::peek::Entry],
) -> Result<Vec<crate::remote::peek::Resolved>, Failure> {
    match app.call(Op::Peek(entries.to_vec()))? {
        Answer::Peek(resolved) => Ok(resolved),
        _ => Err(Failure::Unavailable),
    }
}

pub(super) fn claude(app: &AppBackend, call: ClaudeCall) -> Result<ClaudeAnswer, ClaudeFailure> {
    match app.call(Op::Claude(call))? {
        Answer::Claude(answer) => answer,
        _ => Err(Failure::Unavailable.into()),
    }
}

pub(super) fn tasks(app: &AppBackend, call: tasks::Call) -> Result<Value, tasks::Error> {
    tasks::execute(call, &|op| match app.call(Op::Tasks(op))? {
        Answer::Tasks(answer) => Ok(answer),
        _ => Err(Failure::Unavailable),
    })
}

pub(super) fn devloop(app: &AppBackend, call: devloop::Call) -> Result<Value, Failure> {
    devloop::execute(call, &|op| match app.call(Op::DevLoop(op))? {
        Answer::DevLoop(ans) => Ok(ans),
        _ => Err(Failure::Unavailable),
    })
}

pub(super) fn favorite_on(
    app: &AppBackend,
    pane_id: &str,
    favorite: bool,
    host: Option<&str>,
) -> Result<bool, Failure> {
    match app.call(Op::Favorite {
        favorite,
        host: host.map(str::to_owned),
        pane: pane_id.to_owned(),
    })? {
        Answer::Starred(found) => Ok(found),
        _ => Err(Failure::Unavailable),
    }
}

pub(super) fn prompt(app: &AppBackend, pane_id: &str) -> Result<Option<Prompt>, Failure> {
    match app.call(Op::Prompt(pane_id.to_owned()))? {
        Answer::Prompt(prompt) => Ok(prompt),
        _ => Err(Failure::Unavailable),
    }
}

pub(super) fn choose(app: &AppBackend, pane_id: &str, choose: Choose) -> Result<Value, Failure> {
    app.json(Op::Choose {
        choose,
        pane: pane_id.to_owned(),
    })
}

pub(super) fn rename_tab_on(
    app: &AppBackend,
    tab_id: &str,
    name: &str,
    host: Option<&str>,
) -> Result<Value, Failure> {
    rename_on(app, Renamed::Tab, tab_id, name, host)
}

pub(super) fn rename_on(
    app: &AppBackend,
    what: Renamed,
    id: &str,
    name: &str,
    host: Option<&str>,
) -> Result<Value, Failure> {
    app.json(Op::Rename {
        host: host.map(str::to_owned),
        id: id.to_owned(),
        name: name.to_owned(),
        what,
    })
}

pub(super) fn click(
    app: &AppBackend,
    row: u16,
    offset: u32,
    text: &str,
    revision: &str,
    pane_only: bool,
) -> Result<Value, Failure> {
    app.json(Op::Click {
        row,
        offset,
        text: text.to_owned(),
        revision: revision.to_owned(),
        pane_only,
    })
}

/// Asks the UI thread which job it is; GitHub is read here, off it.
pub(super) fn pr_log(app: &AppBackend, index: usize) -> Result<Value, pr::Error> {
    match app.call(Op::PrLog(index))? {
        Answer::PrLog(source) => pr::read_log(&*source?),
        _ => Err(Failure::Unavailable.into()),
    }
}

/// Asks the UI thread to check the merge, sends it from here, then has
/// the computer say so.
pub(super) fn pr_merge(
    app: &AppBackend,
    head: &str,
    method: MergeMethod,
    device: &str,
) -> Result<Value, pr::Error> {
    let head = head.to_owned();
    let Answer::PrMerge(plan) = app.call(Op::PrMerge { head, method })? else {
        return Err(Failure::Unavailable.into());
    };
    let plan = plan?;
    let (input, number) = (plan.input.clone(), plan.number);
    let (body, merged) = pr::merge(*plan)?;
    // The merge is done whatever this answers: the flash is best effort.
    let device = device.to_owned();
    let _ = app.call(Op::PrMerged {
        device,
        input,
        merged,
        number,
    });
    Ok(body)
}

pub(super) fn attachable(app: &AppBackend) -> Option<Attachable> {
    match app.call(Op::Attachable) {
        Ok(Answer::Attachable(attachable)) => attachable,
        _ => None,
    }
}

/// Asks the UI thread only for the focused window's daemon socket; the
/// daemon and the transcript are read here, off it.
pub(super) fn last_reply(app: &AppBackend, pane_id: &str) -> Result<Option<LastReply>, Failure> {
    // Busy or unanswered is said as such, not as a pane that is not here.
    let Answer::Attachable(Some(focus)) = app.call(Op::Attachable)? else {
        return Err(Failure::Refused(
            "Only an agent on this computer can be read aloud".to_owned(),
        ));
    };
    let pane = pane_get(&focus.socket, pane_id)?;
    let Ok(home) = crate::config::home() else {
        return Ok(None);
    };
    let roots = crate::claude_session::allowed_roots(crate::cost::claude_roots(), &home);
    let read = last_reply::read_pane(&pane, &roots, &home);
    last_reply::answer(read)
}

pub(super) fn chat(app: &AppBackend, pane_id: &str) -> Result<Option<ChatFeed>, Failure> {
    let Answer::Attachable(Some(focus)) = app.call(Op::Attachable)? else {
        return Err(Failure::Refused(
            "Only an agent on this computer can be read".to_owned(),
        ));
    };
    let pane = pane_get(&focus.socket, pane_id)?;
    let Ok(home) = crate::config::home() else {
        return Ok(None);
    };
    let roots = crate::claude_session::allowed_roots(crate::cost::claude_roots(), &home);
    let read = chat::read_pane(&pane, &roots, &home);
    chat::answer(read)
}

/// Asks the UI thread only for the checkout; Git runs here, off it.
pub(super) fn changes(app: &AppBackend) -> Result<Value, Failure> {
    let Answer::Checkout(Some(input)) = app.call(Op::Checkout)? else {
        return Err(Failure::Refused(
            tr("No local Git checkout is focused.").into(),
        ));
    };
    let changes =
        crate::review::changes(&input).map_err(|error| Failure::Refused(error.to_string()))?;
    serde_json::to_value(changes).map_err(|_| Failure::Unavailable)
}

pub(super) fn resolve_confirm(
    app: &AppBackend,
    action: crate::control::Action,
) -> Result<
    Result<crate::remote::confirmed::Resolved, crate::remote::confirmed::Unconfirmable>,
    Failure,
> {
    use crate::control::Action;
    use crate::remote::confirmed::{
        Confirmed, Unconfirmable, checkpoint, git, k8s, process, worktree,
    };
    match action {
        Action::TaskTidy { id } => Ok(worktree::resolve_task_tidy(id)),
        Action::RemoveWorktree { id } => match app
            .call(Op::ResolveConfirm(Action::RemoveWorktree { id }))?
        {
            Answer::Confirm(Ok(resolved)) => match resolved.target {
                Confirmed::RemoveWorktree(target) => Ok(worktree::complete_remove_worktree(target)),
                _ => Ok(Err(Unconfirmable::Changed)),
            },
            Answer::Confirm(Err(err)) => Ok(Err(err)),
            _ => Err(Failure::Unavailable),
        },
        Action::RestoreCheckpoint { id } => {
            let Answer::Checkout(Some(input)) = app.call(Op::Checkout)? else {
                return Ok(Err(Unconfirmable::NoCheckout));
            };
            Ok(checkpoint::resolve(&input, &id))
        }
        Action::KillProcess { pane, pid } => Ok(process::resolve(&pane, pid)),
        Action::K8sScale {
            context,
            namespace,
            deployment,
            replicas,
        } => Ok(k8s::resolve_k8s_scale(
            context, namespace, deployment, replicas,
        )),
        Action::K8sRestart {
            context,
            namespace,
            deployment,
        } => Ok(k8s::resolve_k8s_restart(context, namespace, deployment)),
        Action::ArgoSync { app } => Ok(k8s::resolve_argo_sync(app)),
        Action::ArgoRollback { app, revision } => Ok(k8s::resolve_argo_rollback(app, revision)),
        Action::Push => {
            let Answer::Checkout(Some(input)) = app.call(Op::Checkout)? else {
                return Ok(Err(Unconfirmable::NoCheckout));
            };
            Ok(git::resolve_push(&input))
        }
        Action::PrCreate { title, body } => {
            let Answer::Checkout(Some(input)) = app.call(Op::Checkout)? else {
                return Ok(Err(Unconfirmable::NoCheckout));
            };
            Ok(git::resolve_pr_create(&input, title, body))
        }
        Action::PrQueue => {
            let Answer::PrConfirm(source) = app.call(Op::PrConfirmSource { queue: true })? else {
                return Err(Failure::Unavailable);
            };
            Ok(source.map(|source| git::resolve_pr_queue(&source.target)))
        }
        Action::PrComment { body } => {
            let Answer::PrConfirm(source) = app.call(Op::PrConfirmSource { queue: false })? else {
                return Err(Failure::Unavailable);
            };
            Ok(source.map(|source| git::resolve_pr_comment(&source.target, body)))
        }
        Action::PrReview { kind, body } => {
            let Answer::PrConfirm(source) = app.call(Op::PrConfirmSource { queue: false })? else {
                return Err(Failure::Unavailable);
            };
            Ok(source.map(|source| git::resolve_pr_review(&source.target, kind, body)))
        }
        other => match app.call(Op::ResolveConfirm(other))? {
            Answer::Confirm(resolved) => Ok(resolved),
            _ => Err(Failure::Unavailable),
        },
    }
}

pub(super) fn run_confirmed(
    app: &AppBackend,
    target: crate::remote::confirmed::Confirmed,
    device: &str,
) -> Result<
    Result<crate::remote::confirmed::Outcome, crate::remote::confirmed::Unconfirmable>,
    Failure,
> {
    use crate::remote::confirmed::{
        Confirmed, Unconfirmable, checkpoint, git, k8s, process, worktree,
    };
    match target {
        Confirmed::TaskTidy(target) => ran(worktree::run_task_tidy(&target, device)),
        Confirmed::RemoveWorktree(target) => {
            if let Err(err) = worktree::verify_remove_worktree(&target) {
                return Ok(Err(err));
            }
            let op = Op::RunConfirmed {
                device: device.to_owned(),
                target: Confirmed::RemoveWorktree(target),
            };
            match app.call(op)? {
                Answer::RanConfirmed(ran) => Ok(ran),
                _ => Err(Failure::Unavailable),
            }
        }
        Confirmed::KillProcess(target) => ran(process::run(&target, device)),
        Confirmed::K8sScale(target) => ran(k8s::run_k8s_scale(&target, device)),
        Confirmed::K8sRestart(target) => ran(k8s::run_k8s_restart(&target, device)),
        Confirmed::ArgoSync(target) => ran(k8s::run_argo_sync(&target, device)),
        Confirmed::ArgoRollback(target) => ran(k8s::run_argo_rollback(&target, device)),
        Confirmed::RestoreCheckpoint(target) => {
            let Answer::Checkout(Some(input)) = app.call(Op::Checkout)? else {
                return Ok(Err(Unconfirmable::Changed));
            };
            let still_same = input
                .checkout
                .as_deref()
                .and_then(|path| std::path::Path::new(path).canonicalize().ok())
                .as_deref()
                == Some(target.checkout_path.as_path())
                && input.branch == target.checkout.branch;
            if !still_same {
                return Ok(Err(Unconfirmable::Changed));
            }
            ran(checkpoint::run(&target, device))
        }
        Confirmed::Push(target) => {
            let Answer::Checkout(Some(input)) = app.call(Op::Checkout)? else {
                return Ok(Err(Unconfirmable::Changed));
            };
            let still_same = input
                .checkout
                .as_deref()
                .and_then(|path| std::path::Path::new(path).canonicalize().ok())
                .as_deref()
                == Some(target.checkout_path.as_path())
                && input.branch == target.branch;
            if !still_same {
                return Ok(Err(Unconfirmable::Changed));
            }
            ran(git::run_push(&target, device))
        }
        Confirmed::PrCreate(target) => {
            let Answer::Checkout(Some(input)) = app.call(Op::Checkout)? else {
                return Ok(Err(Unconfirmable::Changed));
            };
            let still_same = input
                .checkout
                .as_deref()
                .and_then(|path| std::path::Path::new(path).canonicalize().ok())
                .as_deref()
                == Some(target.checkout_path.as_path())
                && input.branch == target.branch;
            if !still_same {
                return Ok(Err(Unconfirmable::Changed));
            }
            let Answer::PrTokens(tokens) = app.call(Op::PrTokens)? else {
                return Err(Failure::Unavailable);
            };
            ran(git::run_pr_create(&target, tokens.as_ref(), device))
        }
        Confirmed::PrQueue(target) => {
            let Answer::PrConfirm(source) = app.call(Op::PrConfirmSource { queue: true })? else {
                return Err(Failure::Unavailable);
            };
            match source {
                Ok(source) => ran(git::run_pr_queue(&target, &source, device)),
                Err(_) => Ok(Err(Unconfirmable::Changed)),
            }
        }
        Confirmed::PrComment(target) => {
            let Answer::PrConfirm(source) = app.call(Op::PrConfirmSource { queue: false })? else {
                return Err(Failure::Unavailable);
            };
            match source {
                Ok(source) => ran(git::run_pr_comment(&target, &source, device)),
                Err(_) => Ok(Err(Unconfirmable::Changed)),
            }
        }
        Confirmed::PrReview(target) => {
            let Answer::PrConfirm(source) = app.call(Op::PrConfirmSource { queue: false })? else {
                return Err(Failure::Unavailable);
            };
            match source {
                Ok(source) => ran(git::run_pr_review(&target, &source, device)),
                Err(_) => Ok(Err(Unconfirmable::Changed)),
            }
        }
        other => {
            let op = Op::RunConfirmed {
                device: device.to_owned(),
                target: other,
            };
            match app.call(op)? {
                Answer::RanConfirmed(ran) => Ok(ran),
                _ => Err(Failure::Unavailable),
            }
        }
    }
}

/// A confirmed action that ran here, off the UI thread, as the answer says it.
fn ran(
    result: Result<(), crate::remote::confirmed::Unconfirmable>,
) -> Result<
    Result<crate::remote::confirmed::Outcome, crate::remote::confirmed::Unconfirmable>,
    Failure,
> {
    Ok(result.map(|()| crate::remote::confirmed::Outcome::Ran))
}

/// Runs claude-swap here, off the UI thread: it starts a process and waits.
pub(super) fn switch_profile(app: &AppBackend, name: &str) -> Result<Value, Failure> {
    let home = crate::config::home().map_err(|error| Failure::Refused(error.to_string()))?;
    let swap_js = crate::claude_swap::find_swap_js(
        &home,
        std::env::var_os("CLAUDE_SWAP_JS")
            .as_deref()
            .map(std::path::Path::new),
    );
    crate::claude_swap::switch(&home, name, swap_js.as_deref())
        .map_err(|error| Failure::Refused(error.to_string()))?;
    // The next overview shows the switch, not the cached profile list.
    phone_profiles::lock(&app.profiles).clear();
    Ok(serde_json::json!({ "current": name }))
}
