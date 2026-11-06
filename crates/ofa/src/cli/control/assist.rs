//! `assist`: ask the company's helper model, Haiku by default, to prepare
//! data for the caller: filter raw text (`condense`), `classify` priority and
//! risk, `decide` among candidates, `explain` terminal output or `code`, or
//! `summarize` a result. The text comes
//! on standard input. It runs here, without the app, and only when the
//! company's `[assistant]` table turns it on.
use super::{Args, CliError, unknown};
use crate::assist::Task;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistCommand {
    pub task: Task,
    /// The company whose helper runs; the chosen one without.
    pub company: Option<String>,
}

pub(super) fn assist(args: &mut Args) -> Result<AssistCommand, CliError> {
    // Options first, so `--company SLUG` is never taken for the task.
    let company = args.text_option("--company")?;
    let verb = args.verb().ok_or(CliError::MissingArgument {
        command: "assist",
        what: "TASK",
    })?;
    let task = verb
        .to_str()
        .and_then(Task::parse)
        .ok_or_else(|| unknown("assist", verb))?;
    Ok(AssistCommand { task, company })
}
