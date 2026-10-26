//! Quality gates for software tasks (docs/multi-agent.md, phase 8): once a
//! run's agent is done, its work must pass end-to-end tests
//! ([tester-army/e2e](https://github.com/tester-army/e2e)) and a code
//! review ([alibaba/open-code-review](https://github.com/alibaba/open-code-review)).
//! Both are external command lines on the machine that runs the agent; the
//! app only starts them, reads their JSON reports on a worker thread, and
//! records what they decided in the run's timeline.
//!
//! A failed gate becomes a fix task, typed to the same run's agent through
//! the orchestrator's prompt action, and the gate runs again once the agent
//! is idle, for at most the company's `max_rounds`. A broken environment (a
//! missing tool, key, or setting) stops the loop and tells the user rather
//! than ask the agent to repair it. Running a gate and creating a fix task
//! pass the permission matrix (`run_e2e`, `run_code_review`,
//! `create_fix_task`) and the policy like every other action.

mod controller;
mod decide;
mod kind;
mod outcome;
mod report;
pub(crate) mod risk;
mod runner;
mod sanitize;
mod setup;
mod status;
mod work;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

#[cfg(test)]
pub(crate) use controller::GateLoop;
pub(crate) use controller::{Activity, Chain, Command, Decision, Event, Phase};
pub(crate) use decide::decide;
pub(crate) use kind::GateKind;
pub(crate) use outcome::{EnvError, Finding, Outcome, ReportError};
pub(crate) use runner::{Job, run};
pub(crate) use sanitize::setup_commands;
pub(crate) use setup::e2e_ready;
pub(crate) use status::{GateState, from_entries};
pub(crate) use work::{Background, Polled};
