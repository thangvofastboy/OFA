//! The open repository's quality gates (docs/multi-agent.md, phase 8):
//! each run's gate chain, driven from the host's tick. A gate starts when
//! the user asks, or on its own when a run's agent finishes a turn and the
//! company turns gates on; its tool runs on a thread of its own, its fix
//! tasks go to the run's agent through the orchestrator's own actions, and
//! every step passes the policy first.
mod bar;

use super::{OrchestratorView, rows::Runs};
use crate::{
    company::{self, Gates, RepoRef},
    gates::{
        self, Activity, Background, Chain, Command, EnvError, Event, GateKind, GateState, Job,
        Outcome, Phase, Polled,
    },
    i18n::trk,
    ledger::{self, NewEntry},
    orchestrator::{Action, Error, Notice, Owner},
    policy::{self, Actor, Intent},
};
use gpui::{App, Context};
use herdr_client::{ConnectTarget, protocol::AgentStatus};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

/// One run's gates and who they act for.
struct RunGates {
    actor: Actor,
    chain: Chain,
}

/// The view's gate state.
#[derive(Default)]
pub(super) struct Quality {
    /// Setup checks in flight, by run.
    checks: HashMap<String, Background<bool>>,
    /// Each run's chain, by run id; an ended chain stays for its chips.
    runs: HashMap<String, RunGates>,
    /// Each run's agent status as last seen, to notice a finished turn.
    seen: HashMap<String, AgentStatus>,
    /// The e2e setup instructions, while shown.
    setup: Option<Vec<String>>,
    /// Whether the user closed the setup instructions this session.
    setup_dismissed: bool,
    /// Runs whose gates already started once, so a later turn does not
    /// start them again on its own.
    started: HashSet<String>,
    /// Tool runs in flight, by run; dropping one stops its tool.
    tools: HashMap<String, Background<Outcome>>,
}

/// Why gates could not start on a run.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Refusal {
    // keep-sorted start
    #[error("The run's gates are already running")]
    Busy,
    #[error("No quality gate is turned on for this repository")]
    NoGates,
    #[error("No run {0} in this repository")]
    NotFound(String),
    #[error("Run {0} was started by another application; gates type into OFA's own runs only")]
    NotOwned(String),
    #[error(
        "Quality gates on another host are not supported yet: e2e and ocr run on this machine, and this run is on another host"
    )]
    Remote,
    // keep-sorted end
}

impl OrchestratorView {
    /// The gates of the open repository under the active company.
    pub(super) fn repo_gates(&self, cx: &App) -> Gates {
        let company = company::active(cx);
        let repo = self.snapshot.repo.as_ref();
        let path = repo.map(|info| PathBuf::from(&info.main_root));
        let remote = repo
            .and_then(|info| info.remote.as_ref())
            .map(|remote| remote.url.as_str());
        let home = crate::config::home().ok();
        let place = RepoRef {
            path: path.as_deref(),
            remote,
        };
        company::gates(&company, company.repo_rule(&place, home.as_deref()))
    }

    /// Whether the view lists run `run`.
    pub(crate) fn lists_run(&self, run: &str) -> bool {
        self.snapshot.runs.iter().any(|found| found.id == run)
    }

    /// The checkout and branch of run `run` on this machine; `None` for a
    /// run on another host or without a worktree.
    fn local_checkout(&self, run: &str) -> Option<(PathBuf, String)> {
        if !matches!(
            self.request.target,
            ConnectTarget::Local | ConnectTarget::Session { .. }
        ) {
            return None;
        }
        let workspace = self
            .snapshot
            .runs
            .iter()
            .find(|found| found.id == run)?
            .workspace
            .as_ref()
            .filter(|workspace| workspace.host.is_none())?;
        Some((workspace.path.clone()?, workspace.branch.clone()))
    }

    /// Starts run `run`'s gates, or only `only`, acting for `actor`;
    /// `confirmed` when the user asked for them just now.
    pub(crate) fn start_gates(
        &mut self,
        run: &str,
        only: Option<GateKind>,
        actor: Actor,
        confirmed: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), Refusal> {
        let found = self
            .snapshot
            .runs
            .iter()
            .find(|found| found.id == run)
            .ok_or_else(|| Refusal::NotFound(run.to_owned()))?;
        if found.owner != Owner::HerdrGpui {
            return Err(Refusal::NotOwned(run.to_owned()));
        }
        if self
            .quality
            .runs
            .get(run)
            .is_some_and(|gates| !gates.chain.finished())
        {
            return Err(Refusal::Busy);
        }
        let settings = self.repo_gates(cx);
        let kinds: Vec<GateKind> = match only {
            Some(kind) => vec![kind],
            None => GateKind::ALL
                .into_iter()
                .filter(|kind| kind.enabled(&settings))
                .collect(),
        };
        if kinds.is_empty() {
            return Err(Refusal::NoGates);
        }
        if self.local_checkout(run).is_none() {
            return Err(Refusal::Remote);
        }
        let context = self.policy_context(self.run_subject(run), cx);
        let (chain, commands) = Chain::start(&kinds, settings.max_rounds, confirmed, |intent| {
            gates::decide(&context, &actor, intent)
        })
        .ok_or(Refusal::NoGates)?;
        self.quality.started.insert(run.to_owned());
        self.quality
            .runs
            .insert(run.to_owned(), RunGates { actor, chain });
        self.carry_out(run, commands, cx);
        Ok(())
    }

    /// Hands `event` to run `run`'s chain and carries out what it asks.
    fn feed(&mut self, run: &str, event: Event, cx: &mut Context<Self>) {
        let Some(actor) = self.quality.runs.get(run).map(|gates| gates.actor.clone()) else {
            return;
        };
        let context = self.policy_context(self.run_subject(run), cx);
        let Some(gates) = self.quality.runs.get_mut(run) else {
            return;
        };
        let commands = gates
            .chain
            .handle(event, |intent| gates::decide(&context, &actor, intent));
        self.carry_out(run, commands, cx);
    }

    /// The user's answer to the step waiting on run `run`.
    pub(super) fn answer_gate(&mut self, run: &str, confirmed: bool, cx: &mut Context<Self>) {
        let event = if confirmed {
            Event::Confirmed
        } else {
            Event::Declined
        };
        self.feed(run, event, cx);
        cx.notify();
    }

    fn carry_out(&mut self, run: &str, commands: Vec<Command>, cx: &mut Context<Self>) {
        let Some(actor) = self.quality.runs.get(run).map(|gates| gates.actor.clone()) else {
            return;
        };
        for command in commands {
            match command {
                Command::CheckSetup => {
                    let checking = self.local_checkout(run).map(|(worktree, _)| {
                        Background::start("herdr-gate-setup", move |_| gates::e2e_ready(&worktree))
                    });
                    match checking {
                        Some(Ok(check)) => {
                            self.quality.checks.insert(run.to_owned(), check);
                        }
                        Some(Err(_)) => self.feed(run, Event::SetupChecked(false), cx),
                        None => self.feed(run, Event::Refused(EnvError::Remote.to_string()), cx),
                    }
                }
                Command::Run {
                    kind,
                    round,
                    by_user,
                } => {
                    let actor = if by_user { Actor::User } else { actor.clone() };
                    self.run_tool(run, kind, round, &actor, cx);
                }
                Command::Send {
                    intent,
                    text,
                    entry,
                    by_user,
                } => {
                    let actor = if by_user { Actor::User } else { actor.clone() };
                    let run = run.to_owned();
                    let action = if intent == Intent::CreateFixTask {
                        Action::FixTask {
                            run: run.clone(),
                            text,
                            entry: entry.unwrap_or_default(),
                        }
                    } else {
                        Action::Send {
                            run: run.clone(),
                            text,
                        }
                    };
                    if let Err(error) = self.act_as(action, &actor, cx) {
                        self.feed(&run, Event::Refused(error.to_string()), cx);
                    }
                }
                Command::Record { kind, payload } => {
                    if let (Some(ledger), Some(subject)) = (ledger::global(), self.run_subject(run))
                    {
                        ledger.record(subject, NewEntry::now(kind, &actor.name(), payload));
                        self.timeline.stale();
                    }
                }
                Command::ShowSetup => {
                    if !self.quality.setup_dismissed {
                        let gates = self.repo_gates(cx);
                        let pinned = gates.e2e_setup.pinned_version.as_deref();
                        self.quality.setup = Some(gates::setup_commands(pinned));
                    }
                }
                Command::Notify => self.notify_gates(run),
            }
        }
        cx.notify();
    }

    /// Starts `kind`'s tool on a thread of its own, once the policy grants it.
    fn run_tool(
        &mut self,
        run: &str,
        kind: GateKind,
        round: u32,
        actor: &Actor,
        cx: &mut Context<Self>,
    ) {
        let context = self.policy_context(self.run_subject(run), cx);
        let grant = match policy::check(&context, actor, kind.intent()) {
            Ok(grant) => grant,
            Err(denied) => return self.feed(run, Event::Refused(denied.to_string()), cx),
        };
        let Some((worktree, branch)) = self.local_checkout(run) else {
            return self.feed(
                run,
                Event::Finished(Outcome::EnvError(EnvError::Remote)),
                cx,
            );
        };
        let output_dir = ledger::path()
            .and_then(|path| path.parent().map(PathBuf::from))
            .unwrap_or_else(std::env::temp_dir);
        let job = Job {
            branch,
            kind,
            output_dir,
            round,
            run: run.to_owned(),
            settings: self.repo_gates(cx),
            worktree: Some(worktree),
        };
        match Background::start("herdr-gate", move |cancelled| {
            gates::run(&grant, &job, cancelled)
        }) {
            Ok(tool) => {
                self.quality.tools.insert(run.to_owned(), tool);
            }
            Err(source) => {
                let error = EnvError::Spawn {
                    tool: kind.tool(),
                    source,
                };
                self.feed(run, Event::Finished(Outcome::EnvError(error)), cx);
            }
        }
    }

    /// Tells the user how run `run`'s chain ended.
    fn notify_gates(&mut self, run: &str) {
        let Some(gates) = self.quality.runs.get(run) else {
            return;
        };
        let current = gates.chain.current();
        let gate = current.kind().key();
        let outcome = match current.phase() {
            Phase::Passed { .. } => Ok(trk("Quality gates passed")),
            Phase::Exhausted { findings } => Err(Arc::new(Error::GateExhausted {
                gate,
                rounds: current.max_rounds(),
                findings: *findings,
            })),
            Phase::Error(reason) | Phase::Stopped(reason) => Err(Arc::new(Error::GateStopped {
                gate,
                reason: reason.clone(),
            })),
            _ => return,
        };
        self.notice = Some(Notice { outcome });
    }

    /// Takes finished tool runs and setup checks, and what the runs' agents
    /// are doing; called from the host's tick.
    pub(super) fn poll_gates(&mut self, cx: &mut Context<Self>) {
        let finished: Vec<(String, Outcome)> = self
            .quality
            .tools
            .iter()
            .filter_map(|(run, tool)| match tool.poll() {
                Polled::Waiting => None,
                Polled::Done(outcome) => Some((run.clone(), outcome)),
                Polled::Lost => Some((run.clone(), Outcome::EnvError(EnvError::Cancelled))),
            })
            .collect();
        for (run, outcome) in finished {
            self.quality.tools.remove(&run);
            self.feed(&run, Event::Finished(outcome), cx);
        }
        let checked: Vec<(String, bool)> = self
            .quality
            .checks
            .iter()
            .filter_map(|(run, check)| match check.poll() {
                Polled::Waiting => None,
                Polled::Done(ready) => Some((run.clone(), ready)),
                Polled::Lost => Some((run.clone(), false)),
            })
            .collect();
        for (run, ready) in checked {
            self.quality.checks.remove(&run);
            self.feed(&run, Event::SetupChecked(ready), cx);
        }
        self.watch_agents(cx);
    }

    /// Hands each run's agent turning busy or idle to its chain, and starts
    /// the gates of a run whose agent just finished, when gates are on.
    fn watch_agents(&mut self, cx: &mut Context<Self>) {
        let runs = Runs::new(&self.snapshot.runs, &self.snapshot.sessions, &self.live);
        let statuses: Vec<(String, AgentStatus)> = (0..self.snapshot.runs.len())
            .filter_map(|index| {
                let status = runs.live(index)?.status;
                Some((self.snapshot.runs[index].id.clone(), status))
            })
            .collect();
        let snapshot_runs = &self.snapshot.runs;
        self.quality
            .seen
            .retain(|run, _| snapshot_runs.iter().any(|known| &known.id == run));
        let mut gates_on = None;
        for (run, status) in statuses {
            let before = self.quality.seen.insert(run.clone(), status);
            if before == Some(status) {
                continue;
            }
            let activity = match status {
                AgentStatus::Working | AgentStatus::Blocked => Activity::Busy,
                AgentStatus::Idle | AgentStatus::Done => Activity::Idle,
                AgentStatus::Unknown => continue,
            };
            if self
                .quality
                .runs
                .get(&run)
                .is_some_and(|gates| !gates.chain.finished())
            {
                self.feed(&run, Event::Agent(activity), cx);
                continue;
            }
            let finished_turn = activity == Activity::Idle
                && matches!(before, Some(AgentStatus::Working | AgentStatus::Blocked));
            if !finished_turn || self.quality.started.contains(&run) {
                continue;
            }
            let on = *gates_on.get_or_insert_with(|| self.repo_gates(cx).any());
            if on {
                // A run that cannot take gates, such as another
                // application's, is left alone.
                let _ = self.start_gates(&run, None, Actor::User, false, cx);
            }
        }
    }

    /// What `kind`'s chip on run `run` shows: its live chain's state, else
    /// what the run's timeline last recorded.
    pub(super) fn gate_state(&self, run: &str, kind: GateKind) -> GateState {
        if let Some(state) = self
            .quality
            .runs
            .get(run)
            .and_then(|gates| gates.chain.state(kind))
        {
            return state;
        }
        if self.timeline.current_run() == Some(run) {
            return gates::from_entries(self.timeline.entries(), kind);
        }
        GateState::Pending
    }

    /// Whether run `run`'s gates are running now.
    pub(super) fn gates_busy(&self, run: &str) -> bool {
        self.quality
            .runs
            .get(run)
            .is_some_and(|gates| !gates.chain.finished())
    }

    /// The step of run `run`'s gates waiting for the user, with its gate.
    pub(super) fn gate_question(&self, run: &str) -> Option<(GateKind, Intent)> {
        let current = self.quality.runs.get(run)?.chain.current();
        Some((current.kind(), current.confirming()?))
    }
}
