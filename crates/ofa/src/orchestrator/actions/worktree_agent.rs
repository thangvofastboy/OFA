//! A new worktree with an agent working in it: the Herdr steps of a
//! dispatch, with no run record, so the orchestrator and other callers
//! keep their own records through the hook.

use super::{Error, Result, herdr, place, remember_profile, start, valid_model};
use crate::company::Effort;
use crate::teleport::{AgentKind, Envelope, Host, WorktreeCreated};
use herdr_client::{ConnectTarget, shell_quote};
use std::{path::Path, sync::atomic::AtomicBool};

/// How long `herdr agent start` may wait for the agent to be ready.
const AGENT_START_TIMEOUT_MS: &str = "90000";

/// Flags after a new agent's first prompt: Herdr fails it with
/// `agent_prompt_stalled` when the agent never starts on it (a logged-out
/// profile, a startup dialog), so the launch fails instead of looking busy.
pub(crate) const PROMPT_STARTS: &[&str] = &[
    "--wait",
    "--until",
    "working",
    "--until",
    "blocked",
    "--timeout",
    "15000",
];

/// What [`launch`] creates and starts.
pub(crate) struct Launch<'a> {
    pub(crate) host: &'a Host,
    /// The target `host` reaches, which tells whether the agent is local.
    pub(crate) target: &'a ConnectTarget,
    /// The repository's parent workspace, which gets the new worktree.
    pub(crate) workspace_id: &'a str,
    pub(crate) branch: &'a str,
    /// The commit the branch starts from.
    pub(crate) base: &'a str,
    pub(crate) kind: AgentKind,
    /// Passed as `--model` when it is a plain model name.
    pub(crate) model: Option<&'a str>,
    /// Passed as `--effort`, to Claude only.
    pub(crate) effort: Option<Effort>,
    pub(crate) prompt: &'a str,
    /// Exported as `CLAUDE_CONFIG_DIR` in the pane before the agent starts.
    pub(crate) config_dir: Option<&'a Path>,
    /// The Herdr agent name, from `agent_name()`.
    pub(crate) agent_name: &'a str,
}

/// Creates the worktree, calls `created` with it before anything runs in it,
/// starts the agent in its root pane, and types the prompt there. Removing
/// the worktree after a later failure is the caller's: `created` has seen it.
pub(crate) fn launch(
    launch: &Launch<'_>,
    created: impl FnOnce(&WorktreeCreated) -> Result<()>,
    cancelled: &AtomicBool,
) -> Result<WorktreeCreated> {
    let host = launch.host;
    let output = herdr(
        host,
        &[
            "worktree",
            "create",
            "--workspace",
            launch.workspace_id,
            "--branch",
            launch.branch,
            "--base",
            launch.base,
            "--no-focus",
        ],
        "Creating the worktree",
        cancelled,
    )?;
    let worktree = serde_json::from_slice::<Envelope<WorktreeCreated>>(&output)
        .map_err(|source| Error::OutputJson {
            operation: "Creating the worktree",
            source,
        })?
        .result;
    created(&worktree)?;
    let pane = worktree.root_pane.pane_id.as_str();
    let flags = model_flags(launch.kind, launch.model, launch.effort);
    start_agent(
        &AgentStart {
            config_dir: launch.config_dir,
            flags: &flags,
            host,
            kind: launch.kind,
            name: launch.agent_name,
            pane,
            target: launch.target,
            terminal: worktree.root_pane.terminal_id.as_deref(),
        },
        cancelled,
    )?;
    // The pane is the target: a name could match an agent started elsewhere.
    herdr(
        host,
        &[&["agent", "prompt", pane, launch.prompt], PROMPT_STARTS].concat(),
        "Sending the prompt",
        cancelled,
    )?;
    Ok(worktree)
}

/// An agent to start in a pane already at its shell prompt.
pub(crate) struct AgentStart<'a> {
    /// Exported as `CLAUDE_CONFIG_DIR` in the pane before the agent starts.
    pub(crate) config_dir: Option<&'a Path>,
    /// Passed to the agent after `--`.
    pub(crate) flags: &'a [&'a str],
    pub(crate) host: &'a Host,
    pub(crate) kind: AgentKind,
    /// The Herdr agent name.
    pub(crate) name: &'a str,
    pub(crate) pane: &'a str,
    /// The target `host` reaches, which tells whether the agent is local.
    pub(crate) target: &'a ConnectTarget,
    /// The terminal `pane` runs, as Herdr named it.
    pub(crate) terminal: Option<&'a str>,
}

/// The agent flags for `model`, when it is a plain model name, and
/// `effort`, for Claude only.
pub(crate) fn model_flags(
    kind: AgentKind,
    model: Option<&str>,
    effort: Option<Effort>,
) -> Vec<&str> {
    let mut flags = Vec::new();
    if let Some(model) = model.filter(|model| valid_model(model)) {
        flags.extend(["--model", model]);
    }
    if let Some(effort) = effort.filter(|_| kind == AgentKind::Claude) {
        flags.extend(["--effort", effort.key()]);
    }
    flags
}

/// Exports the profile's session in `wanted.pane`'s shell, starts the agent
/// there with its flags, and remembers the profile of a local one for the
/// Claude session drawer.
pub(crate) fn start_agent(wanted: &AgentStart<'_>, cancelled: &AtomicBool) -> Result<()> {
    let host = wanted.host;
    let pane = wanted.pane;
    let mut args = vec![
        "agent",
        "start",
        wanted.name,
        "--kind",
        wanted.kind.name(),
        "--pane",
        pane,
        "--timeout",
        AGENT_START_TIMEOUT_MS,
    ];
    // The profile's session is the agent's `CLAUDE_CONFIG_DIR`, exported in
    // the pane's shell before the agent starts there.
    if let Some(dir) = wanted.config_dir {
        let line = format!(
            "export CLAUDE_CONFIG_DIR={}",
            shell_quote(&dir.to_string_lossy())
        );
        herdr(
            host,
            &["pane", "run", pane, &line],
            "Selecting the Claude profile",
            cancelled,
        )?;
    }
    if !wanted.flags.is_empty() {
        args.push("--");
        args.extend(wanted.flags);
    }
    let started = start::agent(host, &args, pane, wanted.terminal, cancelled);
    remember_profile(
        started,
        place(wanted.target).0.is_none(),
        wanted.target.socket_path().ok(),
        pane,
        wanted.terminal,
        wanted.config_dir,
    )
}
