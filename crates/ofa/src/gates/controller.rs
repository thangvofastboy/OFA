//! The fix loop of one run's gates, as a pure state machine: it hears what
//! happened (started, the agent went busy or idle, a gate run finished,
//! the user confirmed) and answers with what to do next (check the setup,
//! run the tool, send the agent a prompt, record, tell the user). The view
//! carries those out; tests drive it with a fake runner.
//!
//! Every step that acts asks `decide` first: `Allow` goes on, `Deny` stops
//! the loop, and `Confirm` waits for the user. A loop the user started by
//! hand counts as confirmed for running the gate, but a fix task or a
//! prompt at level `confirm` always waits, since it types into the agent.
use super::{GateKind, GateState, Outcome, sanitize};
use crate::{ledger::TimelineKind, policy::Intent};
use serde_json::json;

/// What the policy says about one step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Allow,
    /// The step waits for the user's confirmation.
    Confirm,
    /// Never: why, as the policy put it.
    Deny(String),
}

/// What the run's agent is doing, from the daemon's snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Activity {
    Busy,
    Idle,
}

#[derive(Debug)]
pub(crate) enum Event {
    Start,
    /// Whether the repository has e2e set up.
    SetupChecked(bool),
    Confirmed,
    Declined,
    Agent(Activity),
    Finished(Outcome),
    /// A step the loop asked for could not get its grant after all.
    Refused(String),
}

/// What the loop asks its host to do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Command {
    /// Look whether the repository has e2e set up, off the UI thread, and
    /// answer with [`Event::SetupChecked`].
    CheckSetup,
    /// Run `kind`'s tool for `round`, answering with [`Event::Finished`].
    /// `by_user` grants it as the user, who confirmed it.
    Run {
        kind: GateKind,
        round: u32,
        by_user: bool,
    },
    /// Type `text` to the run's agent; a fix task records `entry` once sent.
    Send {
        intent: Intent,
        text: String,
        entry: Option<serde_json::Value>,
        by_user: bool,
    },
    Record {
        kind: TimelineKind,
        payload: serde_json::Value,
    },
    /// Show the one-time e2e setup instructions.
    ShowSetup,
    /// Tell the user how the chain ended.
    Notify,
}

/// What a confirmed step goes on to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    WriteTests,
    Run,
    Fix { text: String, findings: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Idle,
    CheckingSetup,
    Confirming {
        intent: Intent,
        next: Next,
    },
    /// The agent was asked to write the e2e tests; `busy` once it started.
    WritingTests {
        busy: bool,
    },
    Running,
    /// The agent has a fix task; `busy` once it started on it.
    Fixing {
        busy: bool,
    },
    Passed {
        flaky: u64,
    },
    /// Every round failed; the last found `findings`.
    Exhausted {
        findings: usize,
    },
    Error(String),
    /// Denied or declined.
    Stopped(String),
}

/// One gate's loop on one run.
#[derive(Clone, Debug)]
pub(crate) struct GateLoop {
    kind: GateKind,
    max_rounds: u32,
    round: u32,
    /// Started by the user's own click, which confirms running the gate.
    confirmed: bool,
    phase: Phase,
    /// Findings of the round before, to compare against.
    previous: Option<usize>,
}

impl GateLoop {
    pub(crate) fn new(kind: GateKind, max_rounds: u32, confirmed: bool) -> Self {
        Self {
            kind,
            max_rounds: max_rounds.max(1),
            round: 0,
            confirmed,
            phase: Phase::Idle,
            previous: None,
        }
    }

    pub(crate) fn kind(&self) -> GateKind {
        self.kind
    }

    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    pub(crate) fn max_rounds(&self) -> u32 {
        self.max_rounds
    }

    /// Whether it has ended, one way or another.
    pub(crate) fn finished(&self) -> bool {
        finished(&self.phase)
    }

    /// The step waiting for the user's confirmation, if any.
    pub(crate) fn confirming(&self) -> Option<Intent> {
        match &self.phase {
            Phase::Confirming { intent, .. } => Some(*intent),
            _ => None,
        }
    }

    /// The state its chip shows.
    pub(crate) fn state(&self) -> GateState {
        let (round, max) = (self.round.max(1), self.max_rounds);
        match &self.phase {
            Phase::Idle => GateState::Pending,
            Phase::Confirming { .. } => GateState::Waiting,
            Phase::CheckingSetup | Phase::WritingTests { .. } | Phase::Running => {
                GateState::Running { round, max }
            }
            Phase::Fixing { .. } => GateState::Fixing { round, max },
            Phase::Passed { flaky } => GateState::Passed {
                round,
                flaky: *flaky,
            },
            Phase::Exhausted { findings } => GateState::Failed {
                round,
                max,
                findings: *findings,
            },
            Phase::Error(reason) | Phase::Stopped(reason) => GateState::Error {
                reason: reason.clone(),
            },
        }
    }

    fn payload(&self) -> serde_json::Value {
        json!({ "gate": self.kind.key(), "round": self.round, "max_rounds": self.max_rounds })
    }

    /// What `event` leads to, asking `decide` before each step that acts.
    pub(crate) fn handle(
        &mut self,
        event: Event,
        mut decide: impl FnMut(Intent) -> Decision,
    ) -> Vec<Command> {
        match (std::mem::replace(&mut self.phase, Phase::Idle), event) {
            (Phase::Idle, Event::Start) => {
                self.round = 1;
                match self.kind {
                    GateKind::E2e => {
                        self.phase = Phase::CheckingSetup;
                        vec![Command::CheckSetup]
                    }
                    GateKind::Checks | GateKind::Review => {
                        self.ask(self.kind.intent(), Next::Run, &mut decide)
                    }
                }
            }
            (Phase::CheckingSetup, Event::SetupChecked(true)) => {
                self.ask(Intent::SendPrompt, Next::WriteTests, &mut decide)
            }
            (Phase::CheckingSetup, Event::SetupChecked(false)) => {
                let mut commands = vec![Command::ShowSetup];
                commands.extend(self.error(super::EnvError::NotSetUp.to_string(), None));
                commands
            }
            (Phase::Confirming { next, .. }, Event::Confirmed) => self.proceed(next, true),
            (Phase::Confirming { .. }, Event::Declined) => {
                self.stop(crate::i18n::tr("You declined the step").to_owned())
            }
            (Phase::WritingTests { .. }, Event::Agent(Activity::Busy)) => {
                self.phase = Phase::WritingTests { busy: true };
                Vec::new()
            }
            (Phase::WritingTests { busy: true }, Event::Agent(Activity::Idle)) => {
                self.ask(self.kind.intent(), Next::Run, &mut decide)
            }
            (Phase::Fixing { .. }, Event::Agent(Activity::Busy)) => {
                self.phase = Phase::Fixing { busy: true };
                Vec::new()
            }
            (Phase::Fixing { busy: true }, Event::Agent(Activity::Idle)) => {
                self.round += 1;
                self.ask(self.kind.intent(), Next::Run, &mut decide)
            }
            (Phase::Running, Event::Finished(outcome)) => self.finish(outcome, &mut decide),
            (phase, Event::Refused(reason)) if !finished(&phase) => self.stop(reason),
            (phase, _) => {
                self.phase = phase;
                Vec::new()
            }
        }
    }

    fn ask(
        &mut self,
        intent: Intent,
        next: Next,
        decide: &mut impl FnMut(Intent) -> Decision,
    ) -> Vec<Command> {
        match decide(intent) {
            Decision::Allow => self.proceed(next, false),
            Decision::Confirm
                if self.confirmed
                    && !matches!(intent, Intent::CreateFixTask | Intent::SendPrompt) =>
            {
                self.proceed(next, true)
            }
            Decision::Confirm => {
                self.phase = Phase::Confirming { intent, next };
                Vec::new()
            }
            Decision::Deny(reason) => self.stop(reason),
        }
    }

    fn proceed(&mut self, next: Next, by_user: bool) -> Vec<Command> {
        match next {
            Next::WriteTests => {
                self.phase = Phase::WritingTests { busy: false };
                vec![Command::Send {
                    intent: Intent::SendPrompt,
                    text: sanitize::write_tests_prompt(),
                    entry: None,
                    by_user,
                }]
            }
            Next::Run => {
                self.phase = Phase::Running;
                vec![
                    Command::Record {
                        kind: TimelineKind::GateStarted,
                        payload: self.payload(),
                    },
                    Command::Run {
                        kind: self.kind,
                        round: self.round,
                        by_user,
                    },
                ]
            }
            Next::Fix { text, findings } => {
                self.phase = Phase::Fixing { busy: false };
                let mut entry = self.payload();
                entry["findings"] = findings.into();
                vec![Command::Send {
                    intent: Intent::CreateFixTask,
                    text,
                    entry: Some(entry),
                    by_user,
                }]
            }
        }
    }

    fn finish(
        &mut self,
        outcome: Outcome,
        decide: &mut impl FnMut(Intent) -> Decision,
    ) -> Vec<Command> {
        match outcome {
            Outcome::Pass { flaky } => {
                self.phase = Phase::Passed { flaky };
                let mut payload = self.payload();
                payload["flaky"] = flaky.into();
                vec![
                    Command::Record {
                        kind: TimelineKind::GatePassed,
                        payload,
                    },
                    Command::Notify,
                ]
            }
            Outcome::EnvError(error) => {
                let output = error.output().map(str::to_owned);
                let mut commands = Vec::new();
                if matches!(error, super::EnvError::NotSetUp) {
                    commands.push(Command::ShowSetup);
                }
                commands.extend(self.error(error.to_string(), output));
                commands
            }
            Outcome::Fail(findings) => {
                let count = findings.len();
                let mut payload = self.payload();
                payload["findings"] = count.into();
                payload["top"] = sanitize::top_titles(&findings, sanitize::TOP_COUNT).into();
                if let Some(previous) = self.previous {
                    payload["previous"] = previous.into();
                }
                self.previous = Some(count);
                let mut commands = vec![Command::Record {
                    kind: TimelineKind::GateFailed,
                    payload,
                }];
                if self.round >= self.max_rounds {
                    self.phase = Phase::Exhausted { findings: count };
                    commands.push(Command::Notify);
                    return commands;
                }
                let text = sanitize::fix_prompt(self.kind, self.round, self.max_rounds, &findings);
                commands.extend(self.ask(
                    Intent::CreateFixTask,
                    Next::Fix {
                        text,
                        findings: count,
                    },
                    decide,
                ));
                commands
            }
        }
    }

    fn error(&mut self, reason: String, output: Option<String>) -> Vec<Command> {
        let mut payload = self.payload();
        payload["reason"] = reason.as_str().into();
        if let Some(output) = output {
            payload["output"] = output.into();
        }
        self.phase = Phase::Error(reason);
        vec![
            Command::Record {
                kind: TimelineKind::GateError,
                payload,
            },
            Command::Notify,
        ]
    }

    fn stop(&mut self, reason: String) -> Vec<Command> {
        let commands = self.error(reason.clone(), None);
        self.phase = Phase::Stopped(reason);
        commands
    }
}

fn finished(phase: &Phase) -> bool {
    matches!(
        phase,
        Phase::Passed { .. } | Phase::Exhausted { .. } | Phase::Error(_) | Phase::Stopped(_)
    )
}

/// A run's enabled gates, taken one after another: the next starts once
/// the one before passed, and a gate that does not pass ends the chain.
#[derive(Clone, Debug)]
pub(crate) struct Chain {
    current: GateLoop,
    /// Gates that passed, with their loops as they ended.
    passed: Vec<GateLoop>,
    rest: Vec<GateKind>,
    max_rounds: u32,
    confirmed: bool,
}

impl Chain {
    /// Starts `kinds` in order; `None` when there are none.
    pub(crate) fn start(
        kinds: &[GateKind],
        max_rounds: u32,
        confirmed: bool,
        decide: impl FnMut(Intent) -> Decision,
    ) -> Option<(Self, Vec<Command>)> {
        let (first, rest) = kinds.split_first()?;
        let mut chain = Self {
            current: GateLoop::new(*first, max_rounds, confirmed),
            passed: Vec::new(),
            rest: rest.to_vec(),
            max_rounds,
            confirmed,
        };
        let commands = chain.current.handle(Event::Start, decide);
        Some((chain, commands))
    }

    pub(crate) fn current(&self) -> &GateLoop {
        &self.current
    }

    /// Whether every gate has ended, passed or not.
    pub(crate) fn finished(&self) -> bool {
        self.current.finished()
    }

    /// The state of `kind`'s chip: its loop's, `Pending` while queued, or
    /// `None` when the chain does not take it.
    pub(crate) fn state(&self, kind: GateKind) -> Option<GateState> {
        if self.current.kind == kind {
            return Some(self.current.state());
        }
        if let Some(done) = self.passed.iter().find(|done| done.kind == kind) {
            return Some(done.state());
        }
        self.rest.contains(&kind).then_some(GateState::Pending)
    }

    /// Hands `event` to the current gate; one that passed starts the next.
    pub(crate) fn handle(
        &mut self,
        event: Event,
        mut decide: impl FnMut(Intent) -> Decision,
    ) -> Vec<Command> {
        let mut commands = self.current.handle(event, &mut decide);
        if matches!(self.current.phase, Phase::Passed { .. }) && !self.rest.is_empty() {
            // Only the chain's end is told.
            commands.retain(|command| *command != Command::Notify);
            let next = self.rest.remove(0);
            let done = std::mem::replace(
                &mut self.current,
                GateLoop::new(next, self.max_rounds, self.confirmed),
            );
            self.passed.push(done);
            commands.extend(self.current.handle(Event::Start, &mut decide));
        }
        commands
    }
}
