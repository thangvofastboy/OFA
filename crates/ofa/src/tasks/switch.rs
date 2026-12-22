//! Changing the claude-swap profile of a running task's Claude agent.
//! Claude Code cannot change its account in place, so the switch stops the
//! task's own agent and starts Claude again in the same pane and worktree
//! under the new profile, resuming the same conversation. Only the user
//! asks for it, from a dialog that confirms it; the worktree is never
//! touched.
use super::profiles::{self, ProfilePick};
use super::{Env, Error, Result, report};
use crate::claude_swap;
use crate::ledger::{Task, TaskState, TimelineKind, actor};
use crate::orchestrator::{AgentStart, model_flags, start_agent, target_at};
use crate::teleport::{AgentKind, Host, claude_project_dir};
use chrono::Utc;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The line typed into the restarted agent, so it goes on with its task
/// rather than sit idle until the watcher ends it unreported.
const CONTINUE: &str =
    "OFA restarted you under another Claude profile. Continue the task where you left off.";
/// How often the stopped agent's pane is read while it exits.
const POLL: Duration = Duration::from_millis(500);
/// How long the agent has to exit after the stop keys.
const STOP_WAIT: Duration = Duration::from_secs(15);

/// What a switch left running.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab and the phone read it")
)]
pub(crate) struct Switched {
    /// The profile the agent runs under now.
    pub(crate) profile: Option<String>,
    /// Whether it resumed Herdr's session id (`--resume`); false when it
    /// continued the worktree's newest conversation (`--continue`).
    pub(crate) resumed: bool,
}

/// Restarts running task `id`'s Claude agent under the profile `pick`
/// names, or the least used other one its tree allows. Any refusal before
/// the agent is stopped leaves it running as it was. Blocks for up to
/// about half a minute: never run it on the UI thread.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab and the phone call it")
)]
pub(crate) fn switch_profile(env: &Env<'_>, id: i64, pick: ProfilePick) -> Result<Switched> {
    switch_within(env, id, pick, POLL, STOP_WAIT)
}

/// [`switch_profile`], reading the stopped pane every `poll` for at most
/// `wait`.
pub(super) fn switch_within(
    env: &Env<'_>,
    id: i64,
    pick: ProfilePick,
    poll: Duration,
    wait: Duration,
) -> Result<Switched> {
    let mut store = env.store()?;
    let task = store.task(id)?.ok_or(Error::NotFound { id })?;
    if task.state != TaskState::Running {
        return Err(Error::NotOpen { id });
    }
    let pane = task.pane.clone().ok_or(Error::NotLaunched { id })?;
    if task.host.is_some() {
        return Err(Error::OnHost { id });
    }
    if task.agent_kind()? != AgentKind::Claude {
        return Err(Error::NotClaude { id });
    }
    let allowed = store
        .limits(task.root_id)?
        .map(|limits| limits.allowed_profiles)
        .unwrap_or_default();
    let current = task.launch_profile.as_deref();
    // A name outside the tree's list is allowed: the user confirms it.
    let (asked, new) = match pick {
        ProfilePick::Named(name) => {
            profiles::check_named(env.home, &name, &allowed)?;
            (Some(name.clone()), name)
        }
        ProfilePick::Auto => {
            let listed = env.home.map(claude_swap::profiles).unwrap_or_default();
            match profiles::auto(&store, &task, &listed, current) {
                Ok(Some(name)) => (None, name),
                Ok(None) | Err(Error::NoAllowedProfile { .. }) => {
                    return Err(Error::NoOtherProfile { id });
                }
                Err(error) => return Err(error),
            }
        }
    };
    if current == Some(new.as_str()) {
        return Err(Error::SameProfile { id, name: new });
    }
    let home = env.home.ok_or(Error::NoOtherProfile { id })?;
    let _fence = Switching::begin(env.ledger, id)?;
    let host = env.host(&target_at(None, task.session.as_deref()))?;
    let shown = host.capture_within(
        &Host::herdr_line(&["agent", "get", &pane]),
        report::STALL,
        env.cancelled,
    );
    let session = shown.as_deref().ok().and_then(session_id);
    let own = report::runs_own_agent(&task, shown).map_err(|source| Error::Script {
        operation: "Reading what the task's pane runs",
        source,
    })?;
    if !own {
        return Err(Error::NotOwnAgent { id });
    }
    let dir = claude_swap::prepare(home, &new, profiles::swap_js(home).as_deref())?.0;
    claude_swap::assigned(&new);
    let switched = (|| -> Result<Switched> {
        let worktree = task.worktree.as_deref().ok_or(Error::NotLaunched { id })?;
        if !shared(&dir, worktree, session.as_deref()) {
            return Err(Error::ConversationNotShared { id });
        }
        // A task that reported or was cancelled meanwhile is never restarted.
        let now = store.task(id)?.ok_or(Error::NotFound { id })?;
        if now.state != TaskState::Running || now.pane != task.pane || now.terminal != task.terminal
        {
            return Err(Error::Superseded { id });
        }
        stop(env, &host, &task, &pane, poll, wait)?;
        let mut flags: Vec<&str> = match session.as_deref() {
            Some(session) => vec!["--resume", session],
            // The worktree is the task's own, so its newest conversation is
            // the task's.
            None => vec!["--continue"],
        };
        let effort = task.effort_level()?;
        flags.extend(model_flags(
            AgentKind::Claude,
            task.model.as_deref(),
            effort,
        ));
        let start_under =
            |config_dir: Option<&Path>| restart(env, &host, &task, &pane, config_dir, &flags);
        if let Err(error) = start_under(Some(&dir)) {
            let restored = restore(env, home, &host, &task, &pane, start_under).is_ok();
            return Err(Error::SwitchFailed {
                id,
                restored,
                source: Box::new(error),
            });
        }
        // shortcut: assumes the pane keeps its terminal across the restart
        // when Herdr's answer names none (spike R0 skipped); confirm on a live
        // Herdr.
        let terminal = host
            .capture_within(
                &Host::herdr_line(&["agent", "get", &pane]),
                report::STALL,
                env.cancelled,
            )
            .ok()
            .and_then(|shown| terminal_id(&shown));
        if !store.set_profile(id, asked.as_deref(), &new, terminal.as_deref(), Utc::now())? {
            // Cancelled meanwhile: its new agent stops too.
            send_keys(env, &host, &pane, &["ctrl+c", "ctrl+c"])?;
            return Err(Error::Superseded { id });
        }
        let resumed = if session.is_some() { "id" } else { "continue" };
        super::note(
            &mut store,
            &task,
            None,
            TimelineKind::TaskProfileChanged,
            actor::USER,
            serde_json::json!({
                "from": current,
                "to": new,
                "resumed": resumed,
            }),
        );
        Ok(Switched {
            profile: Some(new.clone()),
            resumed: session.is_some(),
        })
    })();
    // Only an agent that runs under the new profile holds it. The old
    // profile's hold is kept: `released` drops the newest hold on a name,
    // which may be another agent's, and the ledger no longer counts this
    // task under it.
    if switched.is_err() {
        claude_swap::released(&new);
    }
    switched
}

/// The Claude session id `shown`, what `herdr agent get` answered, names,
/// when it is a canonical UUID.
fn session_id(shown: &[u8]) -> Option<String> {
    let shown = serde_json::from_slice::<serde_json::Value>(shown).ok()?;
    let session = shown.pointer("/result/agent/agent_session")?;
    let field = |name: &str| session.get(name).and_then(serde_json::Value::as_str);
    if field("agent") != Some("claude") || field("kind") != Some("id") {
        return None;
    }
    let id = field("value")?;
    // shortcut: only canonical UUIDs, since the id becomes a file name; widen
    // to `AgentKind::valid_id` if Claude ever names sessions otherwise.
    uuid::Uuid::parse_str(id)
        .ok()
        .filter(|uuid| uuid.to_string() == id)
        .map(|_| id.to_owned())
}

/// The terminal id `shown`, what `herdr agent get` answered, names.
fn terminal_id(shown: &[u8]) -> Option<String> {
    let shown = serde_json::from_slice::<serde_json::Value>(shown).ok()?;
    shown
        .pointer("/result/agent/terminal_id")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

/// Whether the profile session `dir` holds the conversation of the agent
/// working in `worktree`: session `session`'s transcript, or without one any
/// transcript of the worktree. Reads no file, only whether one is there.
fn shared(dir: &Path, worktree: &str, session: Option<&str>) -> bool {
    let project = dir.join("projects").join(claude_project_dir(worktree));
    match session {
        Some(session) => project.join(format!("{session}.jsonl")).is_file(),
        None => std::fs::read_dir(&project).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        }),
    }
}

/// Stops `task`'s agent in `pane` and waits until the pane no longer runs
/// it, reading it every `poll` for at most `wait`.
fn stop(
    env: &Env<'_>,
    host: &Host,
    task: &Task,
    pane: &str,
    poll: Duration,
    wait: Duration,
) -> Result<()> {
    // shortcut: Escape then Ctrl+C twice is a guess at the keys that make
    // Claude Code exit to the shell (spike R0 skipped); confirm on a live
    // Claude, and try `/exit` if they do not.
    send_keys(env, host, pane, &["esc", "ctrl+c", "ctrl+c"])?;
    let deadline = Instant::now() + wait;
    loop {
        // shortcut: an exited agent is guessed to read as `agent_not_found`
        // (spike R0 skipped); any answer other than the task's own agent
        // counts as stopped.
        match report::own_agent(env, host, task, pane) {
            Ok(false) => return Ok(()),
            Ok(true) => {}
            Err(error) => {
                tracing::debug!(%error, task = task.id, "Could not read a stopping agent's pane");
            }
        }
        if Instant::now() >= deadline {
            return Err(Error::StopFailed { id: task.id });
        }
        std::thread::sleep(poll);
    }
}

fn send_keys(env: &Env<'_>, host: &Host, pane: &str, keys: &[&str]) -> Result<()> {
    for &key in keys {
        let line = Host::herdr_line(&["agent", "send-keys", pane, key]);
        host.capture_within(&line, report::STALL, env.cancelled)
            .map_err(|source| Error::Script {
                operation: "Stopping the agent",
                source,
            })?;
    }
    Ok(())
}

/// Starts Claude again in `task`'s `pane` under the session `config_dir`
/// with `flags`, then types the line that has it continue. A line that
/// cannot be typed only logs: the agent runs either way.
fn restart(
    env: &Env<'_>,
    host: &Host,
    task: &Task,
    pane: &str,
    config_dir: Option<&Path>,
    flags: &[&str],
) -> Result<()> {
    let name = task
        .agent_name
        .as_deref()
        .ok_or(Error::NotLaunched { id: task.id })?;
    let target = target_at(None, task.session.as_deref());
    start_agent(
        &AgentStart {
            config_dir,
            flags,
            host,
            kind: AgentKind::Claude,
            name,
            pane,
            target: &target,
            terminal: task.terminal.as_deref(),
        },
        env.cancelled,
    )?;
    let line = Host::herdr_line(&["agent", "prompt", pane, CONTINUE]);
    if let Err(error) = host.capture_within(&line, report::STALL, env.cancelled) {
        tracing::warn!(%error, task = task.id, "Could not tell a restarted agent to continue");
    }
    Ok(())
}

/// Tries once to start `task`'s agent again under its old profile, after
/// the start under the new one failed. Its session already exists, so it
/// needs no `prepare`; without an old profile the new one's export is
/// undone first.
fn restore(
    env: &Env<'_>,
    home: &Path,
    host: &Host,
    task: &Task,
    pane: &str,
    start_under: impl Fn(Option<&Path>) -> Result<()>,
) -> Result<()> {
    let restored = match task.launch_profile.as_deref() {
        Some(old) => start_under(Some(&claude_swap::session_dir(home, old)?)),
        None => {
            let line = Host::herdr_line(&["pane", "run", pane, "unset CLAUDE_CONFIG_DIR"]);
            host.capture_within(&line, report::STALL, env.cancelled)
                .map_err(|source| Error::Script {
                    operation: "Selecting the default Claude account",
                    source,
                })?;
            start_under(None)
        }
    };
    if let Err(error) = &restored {
        tracing::warn!(%error, task = task.id, "Could not start a task's agent again under its old profile; its pane is left at the shell");
    }
    restored
}

/// Marks a task whose agent is being switched, so nothing else types into
/// its pane meanwhile: the watcher leaves it out of its pass, the wake
/// holds its notices, and the user's message is refused. Keyed by the
/// ledger too, since task ids are per ledger.
///
/// The fence lives in memory only. If the app quits during a switch, the
/// task stays `running` under its old `launch_profile`; if its agent was
/// stopped, the watcher ends it `finished_unreported` after its grace, and
/// the user can re-run it.
pub(super) struct Switching {
    key: (PathBuf, i64),
}

static SWITCHING: Mutex<BTreeSet<(PathBuf, i64)>> = Mutex::new(BTreeSet::new());

fn switching() -> MutexGuard<'static, BTreeSet<(PathBuf, i64)>> {
    SWITCHING.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Switching {
    /// Fences task `id` of `ledger`; `SwitchInProgress` when it already is.
    fn begin(ledger: &Path, id: i64) -> Result<Self> {
        let key = (ledger.to_owned(), id);
        if !switching().insert(key.clone()) {
            return Err(Error::SwitchInProgress { id });
        }
        Ok(Self { key })
    }

    /// Whether task `id` of `ledger` is being switched.
    pub(super) fn active(ledger: &Path, id: i64) -> bool {
        switching().contains(&(ledger.to_owned(), id))
    }
}

impl Drop for Switching {
    fn drop(&mut self) {
        switching().remove(&self.key);
    }
}
