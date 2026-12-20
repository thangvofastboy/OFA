//! What the user asks the orchestrator to do: dispatch an agent, stop it,
//! send it text, or remove its worktree. Each runs on its own
//! short-lived thread with its own database connection, so a slow agent
//! start never holds up syncing, and writes only runs OFA owns.

use super::{
    Error, HerdrSession, Owner, Result, Run, RunState, SourceKey, Store,
    error::script,
    model::{Backend, Workspace},
};
use crate::agent_pick::Tuned;
use crate::company::Effort;
use crate::i18n::trk;
use crate::ledger::{NewEntry, RepoLedger, RunMeta, TimelineKind, excerpt};
use crate::policy::{Grant, Intent};
use crate::teleport::{
    self, AgentKind, Envelope, FreshOrigin, Host, HostRepositories, HostSnapshot, SnapshotResult,
    WorkspaceCreated, WorktreeCreated,
};
use chrono::Utc;
use herdr_client::{ConnectTarget, shell_quote};
use std::{path::PathBuf, sync::atomic::AtomicBool};

mod start;
mod tune;

/// How long `herdr agent start` may wait for the agent to be ready.
const AGENT_START_TIMEOUT_MS: &str = "90000";

/// Where actions run: the repository's host and the shared database.
#[derive(Clone)]
pub(crate) struct Site {
    pub(crate) host: Host,
    pub(crate) target: ConnectTarget,
    pub(crate) main_root: String,
    pub(crate) database: PathBuf,
    /// Where the repository's run timelines are recorded, when the app keeps
    /// them; OFA's own ledger, never the shared database.
    pub(crate) ledger: Option<RepoLedger>,
}

/// Another connected host to start the agent on, set up as smart dispatch
/// and fan-out do: the repository found or cloned there, the base commit
/// shipped when it lacks it.
#[derive(Clone, Debug)]
pub(crate) struct Elsewhere {
    pub(crate) origin: FreshOrigin,
    pub(crate) destination: HostRepositories,
    pub(crate) target: ConnectTarget,
}

#[derive(Clone, Debug)]
pub(crate) struct DispatchRequest {
    /// The canonical key of the item the agent works on.
    pub(crate) item_key: String,
    /// The session directory a claude-swap profile gives the agent's Claude
    /// as `CLAUDE_CONFIG_DIR`; settled by tuning, never set by a caller.
    pub(crate) config_dir: Option<PathBuf>,
    /// Passed to Claude Code as `--effort`; settled by tuning.
    pub(crate) effort: Option<Effort>,
    pub(crate) kind: AgentKind,
    /// Passed to the agent as `--model`, when chosen.
    pub(crate) model: Option<String>,
    pub(crate) prompt: String,
    /// An issue to keep in the shared database before the run starts, for a
    /// source the database does not list (Linear's); `None` for the rest.
    pub(crate) record: Option<Box<super::Item>>,
    pub(crate) branch: String,
    /// The Herdr workspace of the repository, whose worktree list gets the
    /// new checkout.
    pub(crate) workspace_id: String,
    /// What the branch starts from; the main checkout's `HEAD` when `None`.
    pub(crate) base: Option<String>,
    /// Another host to start on; the repository's own when `None`.
    pub(crate) elsewhere: Option<Elsewhere>,
    /// The company member the run works as, when the actor is not one,
    /// such as the user approving an autopilot proposal for a member.
    pub(crate) member: Option<String>,
    /// The bundled persona the prompt was framed with, for the run's record.
    pub(crate) persona: Option<String>,
    /// The scheduled routine the dispatch came from, for the run's timeline.
    pub(crate) routine: Option<String>,
    /// The member's tuning settings to settle on the worker, when the
    /// member leaves any to be picked or names a profile, effort, or skills.
    pub(crate) tuning: Option<Box<Tuned>>,
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    Dispatch(Box<DispatchRequest>),
    /// Interrupt a run's agent.
    Stop {
        run: String,
    },
    /// Type `text` to a run's agent as a prompt.
    Send {
        run: String,
        text: String,
    },
    /// Type a quality gate's fix task to a run's agent; `entry` is the
    /// timeline payload recorded once it was typed.
    FixTask {
        run: String,
        text: String,
        entry: serde_json::Value,
    },
    /// Remove a run's worktree and forget the run.
    Remove {
        run: String,
    },
    /// Forget a run's record in OFA, its events and session; the worktree and
    /// the Herdr pane are kept.
    Forget {
        run: String,
    },
    /// Make an issue in the Linear team `source` names.
    LinearCreate {
        source: SourceKey,
        title: String,
        description: Option<String>,
    },
    /// Move a Linear issue to its team's state of `kind`.
    LinearState {
        source: SourceKey,
        id: String,
        kind: LinearKind,
    },
    /// Change a Linear issue's title, description, or priority.
    LinearEdit {
        id: String,
        edit: super::linear::IssueEdit,
    },
    /// Comment on a Linear issue.
    LinearComment {
        id: String,
        text: String,
    },
    /// Archive a Linear issue, which Linear can restore.
    LinearArchive {
        id: String,
    },
}

/// Which of a Linear team's workflow states an issue is moved to. Teams name
/// their states differently, so the state is found by this kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinearKind {
    Started,
    Completed,
    Canceled,
}

impl LinearKind {
    /// Linear's own `type` of the state.
    pub(crate) fn state_type(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Completed => "completed",
            Self::Canceled => "canceled",
        }
    }
}

impl Action {
    /// What the user reads once it succeeded.
    fn done(&self) -> &'static str {
        match self {
            Self::Dispatch(_) => trk("Agent started"),
            Self::Stop { .. } => trk("Agent stopped"),
            Self::Send { .. } => trk("Message sent"),
            Self::FixTask { .. } => trk("Fix task sent"),
            Self::Remove { .. } => trk("Run removed"),
            Self::Forget { .. } => trk("Run forgotten"),
            Self::LinearCreate { .. } => trk("Linear issue created"),
            Self::LinearState { .. } => trk("Linear issue updated"),
            Self::LinearEdit { .. } => trk("Linear issue edited"),
            Self::LinearComment { .. } => trk("Comment added on Linear"),
            Self::LinearArchive { .. } => trk("Linear issue archived"),
        }
    }

    /// What the policy is asked to allow.
    pub(crate) fn intent(&self) -> Intent {
        match self {
            Self::Dispatch(_) => Intent::Dispatch,
            Self::Stop { .. } => Intent::Stop,
            Self::Send { .. } => Intent::SendPrompt,
            Self::FixTask { .. } => Intent::CreateFixTask,
            Self::Remove { .. } => Intent::DeleteWorktree,
            Self::Forget { .. } => Intent::ForgetRun,
            Self::LinearCreate { .. }
            | Self::LinearState { .. }
            | Self::LinearEdit { .. }
            | Self::LinearComment { .. }
            | Self::LinearArchive { .. } => Intent::LinearWrite,
        }
    }

    /// The run it acts on, if it acts on one.
    pub(crate) fn run(&self) -> Option<&str> {
        match self {
            Self::Stop { run }
            | Self::Send { run, .. }
            | Self::FixTask { run, .. }
            | Self::Remove { run }
            | Self::Forget { run } => Some(run),
            Self::Dispatch(_)
            | Self::LinearCreate { .. }
            | Self::LinearState { .. }
            | Self::LinearEdit { .. }
            | Self::LinearComment { .. }
            | Self::LinearArchive { .. } => None,
        }
    }
}

/// Whether `model` is a name an agent's `--model` could take: no spaces,
/// controls, or leading dash, so it cannot become another option.
pub(crate) fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 128
        && !model.starts_with('-')
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '@'))
}

/// Runs `action` to completion, as `grant` allows; the success text, or
/// why it failed.
pub(crate) fn perform(
    site: &Site,
    grant: &Grant,
    action: &Action,
    cancelled: &AtomicBool,
) -> Result<&'static str> {
    grant.require(action.intent())?;
    let actor = grant.actor().name();
    match action {
        Action::Dispatch(request) => {
            let (run, tuned) = dispatch(site, request, cancelled)?;
            let (host, worktree) = checkout(site, request, &run);
            let member = grant
                .actor()
                .member()
                .map(str::to_owned)
                .or_else(|| request.member.clone());
            if host.is_none()
                && let Some(worktree) = &worktree
            {
                let guarded = crate::guard::RunRef {
                    company: Some(grant.company().to_owned()),
                    member: member.clone(),
                    repo: site.ledger.as_ref().map(RepoLedger::repo),
                    run: run.id.clone(),
                };
                crate::guard::install_for_dispatch(&guarded, std::path::Path::new(worktree));
            }
            if let Some(ledger) = &site.ledger {
                let meta = RunMeta {
                    branch: Some(request.branch.clone()),
                    company: Some(grant.company().to_owned()),
                    host,
                    member_id: member,
                    persona: request.persona.clone(),
                    worktree,
                    routine: request.routine.clone(),
                };
                let (agent, model) = (run.agent.clone(), run.model.clone());
                let run = run.id;
                let mut payload = serde_json::json!({
                    "item": request.item_key,
                    "agent": agent,
                    "model": model,
                    "branch": request.branch,
                });
                if let Some(tuned) = &tuned {
                    payload["effort"] = tuned.effort.map(Effort::key).into();
                    payload["profile"] = tuned.profile.clone().into();
                    payload["skills"] = tuned.skills.clone().into();
                }
                if let Some(routine) = &request.routine {
                    payload["routine"] = routine.as_str().into();
                }
                let entry = NewEntry::now(TimelineKind::Dispatched, &actor, payload);
                ledger.dispatched(&run, meta, entry);
            }
        }
        Action::Stop { run } => {
            let (mut store, mut found, session, host) = own_run(site, run)?;
            for key in ["esc", "ctrl+c"] {
                herdr(
                    &host,
                    &["agent", "send-keys", &session.pane_id, key],
                    "Stopping the agent",
                    cancelled,
                )?;
            }
            found.state = RunState::Cancelled;
            found.updated_at = Utc::now();
            store.update_run(&found, Some(&session))?;
            note(
                site,
                run,
                &actor,
                TimelineKind::Stopped,
                serde_json::json!({}),
            );
        }
        Action::Send { run, text } => {
            let (_, _, session, host) = own_run(site, run)?;
            herdr(
                &host,
                &["agent", "prompt", &session.pane_id, text],
                "Sending the message",
                cancelled,
            )?;
            let payload = serde_json::json!({ "text": excerpt(text) });
            note(site, run, &actor, TimelineKind::Prompted, payload);
        }
        Action::FixTask { run, text, entry } => {
            let (_, _, session, host) = own_run(site, run)?;
            herdr(
                &host,
                &["agent", "prompt", &session.pane_id, text],
                "Sending the fix task",
                cancelled,
            )?;
            note(
                site,
                run,
                &actor,
                TimelineKind::FixTaskCreated,
                entry.clone(),
            );
        }
        Action::Remove { run } => {
            let (mut store, found, session) = owned(site, run)?;
            // A run with no session, such as one that failed before its
            // worktree was made, has nothing on a host to remove.
            if let (Some(workspace), Some(session)) = (&found.workspace, &session) {
                remove_worktree(site, session, workspace, cancelled)?;
            }
            store.delete_run(&found.id)?;
        }
        Action::Forget { run } => {
            let (mut store, found, _) = owned(site, run)?;
            store.delete_run(&found.id)?;
        }
        Action::LinearCreate {
            source,
            title,
            description,
        } => {
            let key = super::linear::current_key(|| crate::linear_key::load().ok().flatten())
                .ok_or(super::linear::Error::MissingKey)?;
            let team = super::linear::team(&key, &source.repository)?;
            super::linear::create_issue(&key, &team.id, title, description.as_deref())?;
        }
        Action::LinearState { source, id, kind } => {
            let key = super::linear::current_key(|| crate::linear_key::load().ok().flatten())
                .ok_or(super::linear::Error::MissingKey)?;
            let team = super::linear::team(&key, &source.repository)?;
            let state = super::linear::state_of_kind(&team.states, kind.state_type())?;
            let issue = super::linear::issue_id(&key, id)?;
            super::linear::set_state(&key, &issue, &state.id)?;
        }
        Action::LinearEdit { id, edit, .. } => {
            let key = linear_key()?;
            let issue = super::linear::issue_id(&key, id)?;
            super::linear::update_issue(&key, &issue, edit)?;
        }
        Action::LinearComment { id, text, .. } => {
            let key = linear_key()?;
            let issue = super::linear::issue_id(&key, id)?;
            super::linear::add_comment(&key, &issue, text)?;
        }
        Action::LinearArchive { id, .. } => {
            let key = linear_key()?;
            let issue = super::linear::issue_id(&key, id)?;
            super::linear::archive_issue(&key, &issue)?;
        }
    }
    Ok(action.done())
}

/// The Linear key saved in Settings or set in the environment.
fn linear_key() -> Result<secrecy::SecretString, super::linear::Error> {
    super::linear::current_key(|| crate::linear_key::load().ok().flatten())
        .ok_or(super::linear::Error::MissingKey)
}

/// The SSH destination `run`'s agent works on (`None` for this machine)
/// and its checkout there, as its agent's working directory names it, for
/// attributing transcript costs. A cloud machine's checkout is not
/// recorded: no transcript scan reaches it.
fn checkout(site: &Site, request: &DispatchRequest, run: &Run) -> (Option<String>, Option<String>) {
    let target = request
        .elsewhere
        .as_ref()
        .map_or(&site.target, |elsewhere| &elsewhere.target);
    let Some(path) = run
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.path.as_ref())
    else {
        return (None, None);
    };
    match target {
        ConnectTarget::Local | ConnectTarget::Session { .. } => {
            let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            (None, Some(path.to_string_lossy().into_owned()))
        }
        ConnectTarget::Ssh { target, .. } => (
            Some(target.clone()),
            Some(path.to_string_lossy().into_owned()),
        ),
        _ => (None, None),
    }
}

/// Records what `actor` did to `run` in the timeline, when one is kept.
fn note(site: &Site, run: &str, actor: &str, kind: TimelineKind, payload: serde_json::Value) {
    if let Some(ledger) = &site.ledger {
        ledger.record(run, NewEntry::now(kind, actor, payload));
    }
}

/// A run OFA owns, with its session and the host its agent is on,
/// read fresh from the database.
fn own_run(site: &Site, id: &str) -> Result<(Store, Run, HerdrSession, Host)> {
    let (store, run, session) = owned(site, id)?;
    let session = session.ok_or_else(|| Error::RunNotFound(id.to_owned()))?;
    let host = host_of(site, &session)?;
    Ok((store, run, session, host))
}

/// A run OFA owns and its session, if it has one, read fresh.
fn owned(site: &Site, id: &str) -> Result<(Store, Run, Option<HerdrSession>)> {
    let store = Store::open(&site.database)?;
    let run = store
        .runs()?
        .into_iter()
        .find(|run| run.id == id)
        .ok_or_else(|| Error::RunNotFound(id.to_owned()))?;
    if run.owner != Owner::HerdrGpui {
        return Err(Error::NotOwner(id.to_owned()));
    }
    let session = store
        .sessions()?
        .into_iter()
        .find(|session| session.run_id == id);
    Ok((store, run, session))
}

/// The host a session's agent is on: the repository's own unless the run was
/// dispatched elsewhere.
fn host_of(site: &Site, session: &HerdrSession) -> Result<Host> {
    if (session.host.clone(), session.session.clone()) == place(&site.target) {
        return Ok(site.host.clone());
    }
    Host::new(&target_of(session)).map_err(|_| Error::UnsupportedHost)
}

/// The target a session's host and Herdr session name.
pub(super) fn target_of(session: &HerdrSession) -> ConnectTarget {
    match (&session.host, &session.session) {
        (Some(destination), session) => ConnectTarget::Ssh {
            target: destination.clone(),
            session: session.clone().unwrap_or_else(|| "default".into()),
        },
        (None, Some(name)) => ConnectTarget::Session {
            name: name.clone(),
            development: false,
        },
        (None, None) => ConnectTarget::Local,
    }
}

fn herdr(
    host: &Host,
    args: &[&str],
    operation: &'static str,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>> {
    host.capture(&Host::herdr_line(args), cancelled)
        .map_err(script(operation))
}

/// A run's worktree, removed on the host its session lives on. Herdr's
/// `worktree remove` addresses the workspace the worktree was made for, and
/// Herdr forgets a workspace whose last pane has exited, so the workspace id
/// recorded at dispatch goes stale once the run's pane is gone. A workspace
/// the snapshot still lists goes through Herdr, which also closes its panes;
/// a gone one has its recorded checkout removed with git, which only the
/// workspace could have asked Herdr to do.
fn remove_worktree(
    site: &Site,
    session: &HerdrSession,
    workspace: &Workspace,
    cancelled: &AtomicBool,
) -> Result<()> {
    const READING: &str = "Reading the workspaces";
    const REMOVING: &str = "Removing the worktree";
    let host = host_of(site, session)?;
    let alive = host_snapshot(&host, READING, cancelled)?;
    if alive.workspace(&workspace.id).is_some() {
        herdr(
            &host,
            &[
                "worktree",
                "remove",
                "--workspace",
                &workspace.id,
                "--force",
            ],
            REMOVING,
            cancelled,
        )?;
        return Ok(());
    }
    // Without the workspace only its checkout could remain; a run without
    // a recorded one has nothing on the host to remove.
    let Some(path) = workspace.path.as_deref() else {
        return Ok(());
    };
    // Removed from inside, so Git resolves its own repository: a common
    // directory it prints relative to the checkout would not resolve from
    // the shell's directory. Git refuses a main working tree.
    let body = format!(
        "path={path}\n\
         [ -d \"$path\" ] || exit 0\n\
         git -C \"$path\" worktree remove --force .\n",
        path = shell_quote(&path.to_string_lossy()),
    );
    host.capture(&body, cancelled).map_err(script(REMOVING))?;
    Ok(())
}

/// The SSH destination and Herdr session a target names, as sessions record.
pub(super) fn place(target: &ConnectTarget) -> (Option<String>, Option<String>) {
    match target {
        ConnectTarget::Ssh { target, session } => (Some(target.clone()), Some(session.clone())),
        ConnectTarget::Session { name, .. } => (None, Some(name.clone())),
        _ => (None, None),
    }
}

/// The longest name Herdr's `agent start` accepts. A name must also start
/// with a lowercase letter and hold only lowercase letters, digits, `-`, or `_`.
const MAX_AGENT_NAME_LEN: usize = 32;

/// A Herdr agent name no other application or run uses.
pub(super) fn agent_name() -> String {
    const PREFIX: &str = "ofa-";
    // A UUID's simple form is 32 hex digits, so the slice stays in range.
    let hex = uuid::Uuid::new_v4().simple().to_string();
    format!("{PREFIX}{}", &hex[..MAX_AGENT_NAME_LEN - PREFIX.len()])
}

/// Where the new worktree goes: the host, its target, the workspace whose
/// repository gets it, and the base commit.
struct Destination {
    host: Host,
    target: ConnectTarget,
    workspace_id: String,
    commit: String,
    prepared: Option<teleport::Prepared>,
}

/// Starts the run `request` asks for; its id once the agent has its prompt.
fn dispatch(
    site: &Site,
    request: &DispatchRequest,
    cancelled: &AtomicBool,
) -> Result<(Run, Option<tune::Applied>)> {
    // Settle the member's tuning first: it may change the AI and the model.
    let tuned = request
        .tuning
        .as_deref()
        .map(|tuned| {
            let host = request
                .elsewhere
                .as_ref()
                .map_or(&site.host, |elsewhere| &elsewhere.destination.place.host);
            tune::apply(host, tuned, request)
        })
        .transpose()?;
    let settled;
    let request = match &tuned {
        Some(applied) => {
            settled = applied.clone().into_request(request);
            &settled
        }
        None => request,
    };
    let mut store = Store::open(&site.database)?;
    if let Some(item) = &request.record {
        store.save_item(item)?;
    }
    let name = agent_name();
    let now = Utc::now();
    let mut run = Run {
        id: uuid::Uuid::new_v4().hyphenated().to_string(),
        item_key: request.item_key.clone(),
        workspace: None,
        agent: request.kind.name().to_owned(),
        model: request.model.clone(),
        state: RunState::Provisioning,
        message: None,
        session_id: Some(name.clone()),
        started_at: now,
        updated_at: now,
        owner: Owner::HerdrGpui,
    };
    store.save_run(&run, None)?;
    let mut created: Option<(Host, String)> = None;
    let outcome = destination(site, request, cancelled).and_then(|destination| {
        let outcome = launch(
            &destination,
            request,
            &name,
            &mut run,
            &mut store,
            &mut created,
            cancelled,
        );
        // The new branch keeps the shipped commit; its reference can go.
        if let Some(prepared) = &destination.prepared {
            prepared.finish(&AtomicBool::new(false));
        }
        outcome
    });
    if let Err(error) = &outcome {
        // Undo the checkout of a run that never got going; the branch stays.
        // A checkout that would not go keeps its session, which names the
        // host, so Remove can try again; one that went is no longer the run's.
        let mut kept = None;
        if let Some((host, workspace)) = created {
            let removed = herdr(
                &host,
                &["worktree", "remove", "--workspace", &workspace, "--force"],
                "Removing the worktree",
                &AtomicBool::new(false),
            );
            if removed.is_ok() {
                run.workspace = None;
            } else {
                kept = store
                    .sessions()?
                    .into_iter()
                    .find(|session| session.run_id == run.id);
            }
        }
        run.state = RunState::Failed;
        run.message = Some(error.to_string().chars().take(500).collect());
        run.updated_at = Utc::now();
        // A run removed meanwhile stays removed; the failure is still told.
        match store.update_run(&run, kept.as_ref()) {
            Ok(()) | Err(Error::RunNotFound(_)) => {}
            Err(error) => return Err(error),
        }
    }
    outcome.map(|()| (run, tuned))
}

fn destination(
    site: &Site,
    request: &DispatchRequest,
    cancelled: &AtomicBool,
) -> Result<Destination> {
    let base = request.base.as_deref().unwrap_or("HEAD");
    if let Some(elsewhere) = &request.elsewhere {
        let commit =
            teleport::base_commit(&elsewhere.origin, base, cancelled).map_err(Error::Teleport)?;
        let prepared = teleport::prepare(
            &elsewhere.origin,
            &elsewhere.destination,
            &commit,
            &mut |_| {},
            cancelled,
        )
        .map_err(Error::Teleport)?;
        return Ok(Destination {
            host: elsewhere.destination.place.host.clone(),
            target: elsewhere.target.clone(),
            workspace_id: prepared.repository.workspace_id.clone(),
            commit,
            prepared: Some(prepared),
        });
    }
    let body = format!(
        "git -C {} rev-parse --verify --quiet {}\n",
        shell_quote(&site.main_root),
        shell_quote(&format!("{base}^{{commit}}")),
    );
    let commit = site
        .host
        .capture(&body, cancelled)
        .map_err(script("Reading the base commit"))?;
    let commit = String::from_utf8_lossy(&commit).trim().to_owned();
    if commit.len() < 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::Output {
            operation: "Reading the base commit",
        });
    }
    Ok(Destination {
        host: site.host.clone(),
        target: site.target.clone(),
        workspace_id: parent_workspace(site, &request.workspace_id, cancelled)?,
        commit,
        prepared: None,
    })
}

/// The host's workspaces, tabs, and panes, as `herdr api snapshot` reports
/// them.
fn host_snapshot(
    host: &Host,
    operation: &'static str,
    cancelled: &AtomicBool,
) -> Result<HostSnapshot> {
    let output = herdr(host, &["api", "snapshot"], operation, cancelled)?;
    serde_json::from_slice::<Envelope<SnapshotResult>>(&output)
        .map(|envelope| envelope.result.snapshot)
        .map_err(|source| Error::OutputJson { operation, source })
}

/// The workspace new worktrees of `workspace_id`'s repository are created
/// from. Herdr creates them only from a repository's parent workspace, so a
/// view opened in a linked worktree goes through its parent, opening one on
/// the main checkout when none is.
fn parent_workspace(site: &Site, workspace_id: &str, cancelled: &AtomicBool) -> Result<String> {
    const READING: &str = "Reading the workspaces";
    const OPENING: &str = "Opening the repository";
    let snapshot = host_snapshot(&site.host, READING, cancelled)?;
    if let Some(parent) = parent_of(&snapshot, workspace_id) {
        return Ok(parent.to_owned());
    }
    let output = herdr(
        &site.host,
        &[
            "workspace",
            "create",
            "--cwd",
            &site.main_root,
            "--no-focus",
        ],
        OPENING,
        cancelled,
    )?;
    Ok(
        serde_json::from_slice::<Envelope<WorkspaceCreated>>(&output)
            .map_err(|source| Error::OutputJson {
                operation: OPENING,
                source,
            })?
            .result
            .workspace
            .workspace_id,
    )
}

/// `workspace_id` unless it is a linked worktree, else an open parent
/// workspace of its repository; `None` when no parent is open. A workspace
/// the snapshot lacks is passed through for Herdr to report.
pub(super) fn parent_of<'a>(snapshot: &'a HostSnapshot, workspace_id: &'a str) -> Option<&'a str> {
    let Some(linked) = snapshot
        .workspace(workspace_id)
        .and_then(|workspace| workspace.worktree.as_ref())
        .filter(|tree| tree.is_linked_worktree)
    else {
        return Some(workspace_id);
    };
    snapshot
        .workspaces
        .iter()
        .find(|workspace| {
            workspace
                .worktree
                .as_ref()
                .is_some_and(|tree| tree.repo_key == linked.repo_key && !tree.is_linked_worktree)
        })
        .map(|workspace| workspace.workspace_id.as_str())
}

/// Passes `started` on, first remembering the profile a local agent was
/// started with, for the Claude session drawer: only once it has started,
/// and only with the terminal it runs in, since Herdr reuses pane ids.
pub(super) fn remember_profile<T>(
    started: Result<T>,
    local: bool,
    socket: Option<PathBuf>,
    pane_id: &str,
    terminal_id: Option<&str>,
    config_dir: Option<&std::path::Path>,
) -> Result<T> {
    if started.is_ok()
        && local
        && let (Some(socket), Some(terminal_id), Some(config_dir)) =
            (socket, terminal_id, config_dir)
    {
        crate::claude_session::launches::record(
            socket,
            pane_id.to_owned(),
            terminal_id.to_owned(),
            config_dir.to_owned(),
        );
    }
    started
}

fn launch(
    destination: &Destination,
    request: &DispatchRequest,
    name: &str,
    run: &mut Run,
    store: &mut Store,
    created_workspace: &mut Option<(Host, String)>,
    cancelled: &AtomicBool,
) -> Result<()> {
    let host = &destination.host;
    let output = herdr(
        host,
        &[
            "worktree",
            "create",
            "--workspace",
            &destination.workspace_id,
            "--branch",
            &request.branch,
            "--base",
            &destination.commit,
            "--no-focus",
        ],
        "Creating the worktree",
        cancelled,
    )?;
    let created = serde_json::from_slice::<Envelope<WorktreeCreated>>(&output)
        .map_err(|source| Error::OutputJson {
            operation: "Creating the worktree",
            source,
        })?
        .result;
    *created_workspace = Some((host.clone(), created.workspace.workspace_id.clone()));
    let (ssh, session) = place(&destination.target);
    run.workspace = Some(Workspace {
        backend: Backend::Herdr,
        id: created.workspace.workspace_id.clone(),
        host: ssh.clone(),
        path: Some(created.worktree.path.clone().into()),
        branch: request.branch.clone(),
    });
    run.state = RunState::Starting;
    run.updated_at = Utc::now();
    let herdr_session = HerdrSession {
        run_id: run.id.clone(),
        host: ssh,
        session,
        workspace_id: created.workspace.workspace_id,
        pane_id: created.root_pane.pane_id,
        agent_name: name.to_owned(),
        updated_at: run.updated_at,
    };
    store.update_run(run, Some(&herdr_session))?;
    let mut start = vec![
        "agent",
        "start",
        name,
        "--kind",
        request.kind.name(),
        "--pane",
        &herdr_session.pane_id,
        "--timeout",
        AGENT_START_TIMEOUT_MS,
    ];
    // The profile's session is the agent's `CLAUDE_CONFIG_DIR`, exported in
    // the pane's shell before the agent starts there.
    if let Some(dir) = &request.config_dir {
        let line = format!(
            "export CLAUDE_CONFIG_DIR={}",
            shell_quote(&dir.to_string_lossy())
        );
        herdr(
            host,
            &["pane", "run", &herdr_session.pane_id, &line],
            "Selecting the Claude profile",
            cancelled,
        )?;
    }
    let mut agent_flags: Vec<&str> = Vec::new();
    if let Some(model) = request.model.as_deref().filter(|model| valid_model(model)) {
        agent_flags.extend(["--model", model]);
    }
    if let Some(effort) = request.effort.filter(|_| request.kind == AgentKind::Claude) {
        agent_flags.extend(["--effort", effort.key()]);
    }
    if !agent_flags.is_empty() {
        start.push("--");
        start.extend(agent_flags);
    }
    let started = start::agent(
        host,
        &start,
        &herdr_session.pane_id,
        created.root_pane.terminal_id.as_deref(),
        cancelled,
    );
    remember_profile(
        started,
        herdr_session.host.is_none(),
        destination.target.socket_path().ok(),
        &herdr_session.pane_id,
        created.root_pane.terminal_id.as_deref(),
        request.config_dir.as_deref(),
    )?;
    // The pane is the target: a name could match an agent started elsewhere.
    herdr(
        host,
        &["agent", "prompt", &herdr_session.pane_id, &request.prompt],
        "Sending the prompt",
        cancelled,
    )?;
    run.state = RunState::Running;
    run.updated_at = Utc::now();
    store.update_run(run, Some(&herdr_session))?;
    Ok(())
}
