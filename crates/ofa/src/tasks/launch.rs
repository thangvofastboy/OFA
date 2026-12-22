//! Starting a `Starting` task's agent: its worktree from a base branch,
//! the push guard of the company the root was authorized under, an agent
//! with its prompt, and a claude-swap profile for Claude. A launch that
//! fails marks the task `failed` and removes the worktree it created; the
//! branch stays.
use super::{Env, Error, Result, profiles, prompt};
use crate::claude_swap;
use crate::ledger::{ReasonChange, RunMeta, Store, Task, TaskLaunch, TaskState};
use crate::orchestrator::{self, Launch, agent_name, base_commit, parent_workspace, place};
use crate::teleport::Host;
use chrono::Utc;
use herdr_client::ConnectTarget;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// Where a task's agent was started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Launched {
    pub(super) branch: String,
    pub(super) pane: String,
}

/// Where and from what a task starts.
pub(super) struct Origin<'a> {
    /// The ref the new branch starts from.
    pub(super) base: &'a str,
    /// The slug of the company the root was authorized under, whose push
    /// guard the worktree gets.
    pub(super) company: Option<&'a str>,
    pub(super) host: &'a Host,
    pub(super) prompt: &'a str,
    pub(super) target: &'a ConnectTarget,
    /// A Herdr workspace of the repository; its parent gets the worktree.
    pub(super) workspace: &'a str,
}

/// Starts child `id`, which must be `Starting`: from its `after` task's
/// branch when it has one, else its parent's, on its parent's host, under
/// its root's company.
pub(super) fn child(env: &Env<'_>, store: &mut Store, id: i64) -> Result<Launched> {
    failing(store, id, |store| {
        let child = store.task(id)?.ok_or(Error::NotFound { id })?;
        let parent_id = child.parent_id.ok_or(Error::NotFound { id })?;
        let parent = store
            .task(parent_id)?
            .ok_or(Error::NotFound { id: parent_id })?;
        let base_task = match child.after_id {
            Some(after) => store.task(after)?.ok_or(Error::NotFound { id: after })?,
            None => parent.clone(),
        };
        let base = base_task
            .branch
            .ok_or(Error::NotLaunched { id: base_task.id })?;
        let workspace = parent
            .workspace
            .as_deref()
            .ok_or(Error::NotLaunched { id: parent.id })?;
        let target = orchestrator::target_at(parent.host.as_deref(), parent.session.as_deref());
        let host = env.host(&target)?;
        let prompt = prompt::child(&child);
        let company = store.company(child.root_id)?;
        let origin = Origin {
            base: &base,
            company: company.as_deref(),
            host: &host,
            prompt: &prompt,
            target: &target,
            workspace,
        };
        worktree(env, store, &child, &origin)
    })
}

/// Runs `launch` for task `id`; when it fails, marks the task `failed` if
/// it is still `starting` and wraps the cause with the task's id and
/// whether this call made that change ([`Error::LaunchFailed`]'s
/// `marked`), so only the one that ended the task notes its end.
pub(super) fn failing(
    store: &mut Store,
    id: i64,
    launch: impl FnOnce(&mut Store) -> Result<Launched>,
) -> Result<Launched> {
    launch(store).map_err(|error| {
        let failed = store.transition(
            id,
            &[TaskState::Starting],
            TaskState::Failed,
            ReasonChange::Keep,
            Utc::now(),
        );
        let marked = failed.unwrap_or_else(|failure| {
            tracing::warn!(%failure, task = id, "Could not mark the task failed");
            false
        });
        Error::LaunchFailed {
            id,
            marked,
            source: Box::new(error),
        }
    })
}

/// Creates `task`'s worktree as `origin` says, records it in the ledger
/// and guards it as soon as it exists, and starts the agent; removes the
/// worktree when a later step fails.
pub(super) fn worktree(
    env: &Env<'_>,
    store: &mut Store,
    task: &Task,
    origin: &Origin<'_>,
) -> Result<Launched> {
    let host = origin.host;
    let main_root = crate::policy::main_checkout(&task.repo)
        .to_string_lossy()
        .into_owned();
    let commit = base_commit(host, &main_root, origin.base, env.cancelled)?;
    let workspace_id = parent_workspace(host, &main_root, origin.workspace, env.cancelled)?;
    let kind = task.agent_kind()?;
    let branch = prompt::branch(task);
    let name = agent_name();
    let picked = profiles::pick(env, store, host, task)?;
    let started = (|| -> Result<Launched> {
        let config_dir = picked.as_ref().map(|(_, dir)| dir.as_path());
        let wanted = Launch {
            host,
            target: origin.target,
            workspace_id: &workspace_id,
            branch: &branch,
            base: &commit,
            kind,
            model: task.model.as_deref(),
            effort: task.effort_level()?,
            prompt: origin.prompt,
            config_dir,
            agent_name: &name,
        };
        let (ssh, session) = place(origin.target);
        let session =
            super::recorded_session(ssh.as_deref(), session.as_deref()).map(str::to_owned);
        let mut created_workspace = None;
        let mut refused = None;
        let launched = orchestrator::launch(
            &wanted,
            |created| {
                created_workspace = Some(created.workspace.workspace_id.clone());
                let record = TaskLaunch {
                    host: ssh.clone(),
                    session: session.clone(),
                    workspace: Some(created.workspace.workspace_id.clone()),
                    pane: Some(created.root_pane.pane_id.clone()),
                    terminal: created.root_pane.terminal_id.clone(),
                    agent_name: Some(name.clone()),
                    worktree: Some(created.worktree.path.clone()),
                    branch: Some(branch.clone()),
                    base: Some(commit.clone()),
                    profile: picked.as_ref().map(|(name, _)| name.clone()),
                };
                // The hook can only stop the launch with the orchestrator's
                // error; the real cause waits in `refused`.
                match store.set_launch(task.id, &record, Utc::now()) {
                    Ok(true) => {
                        // Guarded before the agent starts, so it never pushes
                        // unguarded.
                        if host.is_local() {
                            let guarded = crate::guard::RunRef {
                                company: origin.company.map(str::to_owned),
                                member: None,
                                repo: None,
                                run: super::run_key(task.id),
                            };
                            (env.guard)(&guarded, Path::new(&created.worktree.path));
                        }
                        let run = RunMeta {
                            branch: Some(branch.clone()),
                            company: origin.company.map(str::to_owned),
                            host: ssh.clone(),
                            worktree: Some(created.worktree.path.clone()),
                            ..RunMeta::default()
                        };
                        record_run(store, task, &run);
                        Ok(())
                    }
                    Ok(false) => {
                        refused = Some(Error::Superseded { id: task.id });
                        Err(orchestrator::Error::Cancelled)
                    }
                    Err(error) => {
                        refused = Some(error.into());
                        Err(orchestrator::Error::Cancelled)
                    }
                }
            },
            env.cancelled,
        );
        let created = match launched {
            Ok(created) => created,
            Err(error) => {
                // A task still starting fails with its worktree gone; one that
                // moved on meanwhile follows the lost-race rule, so one the
                // watcher adopted, or that cannot be read, keeps it.
                if let Some(workspace) = created_workspace {
                    let now = store.task(task.id);
                    let starting =
                        matches!(&now, Ok(Some(now)) if now.state == TaskState::Starting);
                    if starting || !keeps_worktree(&now) {
                        remove_worktree(host, &workspace);
                    }
                }
                return Err(refused.unwrap_or(Error::Orchestrator(error)));
            }
        };
        // A task cancelled while its agent started keeps no agent or worktree.
        let running = store.transition(
            task.id,
            &[TaskState::Starting],
            TaskState::Running,
            ReasonChange::Keep,
            Utc::now(),
        );
        match running {
            Ok(true) => {}
            Ok(false) => {
                let now = store.task(task.id);
                if !keeps_worktree(&now) {
                    remove_worktree(host, &created.workspace.workspace_id);
                    return Err(Error::Superseded { id: task.id });
                }
                if let Err(error) = now {
                    tracing::warn!(%error, task = task.id, "Could not read a task whose launch lost a race; its worktree is kept");
                    return Err(error.into());
                }
            }
            Err(error) => {
                remove_worktree(host, &created.workspace.workspace_id);
                return Err(error.into());
            }
        }
        Ok(Launched {
            branch,
            pane: created.root_pane.pane_id,
        })
    })();
    // Only an agent that started holds its profile.
    if let (Err(_), Some((name, _))) = (&started, &picked) {
        claude_swap::released(name);
    }
    started
}

/// Whether a launch whose `starting` to `running` step lost a race keeps
/// its worktree, given the task as `now` re-reads it. Only a task cancelled,
/// or failed without a report (as when the watcher took the launch for
/// lost), loses it. One the watcher adopted runs on; one its agent
/// reported on has work in it; one that cannot be read is not known to be
/// done with it. A kept worktree's agent keeps its profile, except when the
/// task could not be read, or the launch itself failed (as when cancelled
/// at its deadline): that launch fails and releases the profile.
pub(super) fn keeps_worktree(now: &crate::ledger::Result<Option<Task>>) -> bool {
    let Ok(Some(task)) = now else {
        return true;
    };
    match task.state {
        TaskState::Cancelled => false,
        TaskState::Failed => task.report_status.is_some(),
        _ => true,
    }
}

/// Records `task`'s run as `run` says, keyed `task-<id>`, so the cost
/// scanner gives the transcripts in its worktree to the task. A failure only
/// logs: the agent still starts, its spend unattributed.
fn record_run(store: &mut Store, task: &Task, run: &RunMeta) {
    let Some(repo) = super::repository_id(run.host.as_deref(), &task.repo) else {
        return;
    };
    if let Err(error) = store.save_meta(repo, &super::run_key(task.id), run) {
        tracing::warn!(%error, task = task.id, "Could not record the task's run for its spend");
    }
}

/// Removes a failed launch's worktree, as a failed dispatch does: with a
/// fresh cancel flag, so a cancelled launch still cleans up.
fn remove_worktree(host: &Host, workspace: &str) {
    let line = Host::herdr_line(&["worktree", "remove", "--workspace", workspace, "--force"]);
    if let Err(error) = host.capture(&line, &AtomicBool::new(false)) {
        tracing::warn!(%error, workspace, "Could not remove a failed task's worktree");
    }
}
