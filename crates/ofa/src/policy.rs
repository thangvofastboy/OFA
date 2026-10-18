//! The one gate every action the app or an agent takes passes: dispatching,
//! prompting, stopping, removing, merging, and review verdicts
//! (docs/multi-agent.md, phase 5).
//!
//! [`authorize`] is pure: it weighs an [`Intent`] by an [`Actor`] against a
//! [`Context`] the caller gathered, the active company with the facts it
//! needs, and answers with a [`Grant`] or why it is [`Denied`]. Only this
//! module can build a `Grant`, and `orchestrator::actions::perform`,
//! `pr_actions`, and fan-out launches take one, so nothing reaches them
//! without passing here. [`check`] also records each denial in the run's
//! timeline.

mod authorize;
mod error;
mod glob;
mod model;
mod record;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use authorize::{authorize, authorize_push};
pub use error::Denied;
pub(crate) use glob::glob_matches;
pub(crate) use model::{Actor, Context, Grant, Intent, Verdict, Warning, main_checkout};
#[cfg(test)]
pub(crate) use record::read_review;
pub(crate) use record::{Gate, check, check_push_with, check_with};
