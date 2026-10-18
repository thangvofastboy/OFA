//! `gate`: a run's quality gates. `status` is answered here from the
//! ledger; `run` asks the running app to start one gate on a run, through
//! the company's policy like the app's own Run gates button.
use super::{Args, CliError, unknown};
use crate::gates::GateKind;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GateCommand {
    /// Where each gate of a run stands, from herdr-vgui's ledger.
    Status {
        run: String,
        /// A checkout whose repository the run must belong to.
        repo: Option<PathBuf>,
    },
    /// Start one gate on a run in the app.
    Run { gate: GateKind, run: String },
}

pub(super) fn gate(args: &mut Args) -> Result<GateCommand, CliError> {
    // Options first, so `--run ID` is never taken for the verb.
    let run = args
        .text_option("--run")?
        .map(|run| {
            Some(run)
                .filter(|run| run.chars().count() <= crate::ledger::MAX_RUN_CHARS)
                .ok_or(CliError::InvalidValue("--run"))
        })
        .transpose()?;
    let repo = args.option("--repo")?.map(PathBuf::from);
    let Some(verb) = args.verb() else {
        return Err(CliError::InvalidValue("status|run"));
    };
    match verb.to_str() {
        Some("status") => Ok(GateCommand::Status {
            run: run.ok_or(CliError::MissingValue("--run"))?,
            repo,
        }),
        Some("run") => {
            if repo.is_some() {
                return Err(CliError::UnknownOption("--repo".into()));
            }
            let gate = args
                .verb()
                .and_then(|word| word.to_str().and_then(GateKind::parse))
                .ok_or(CliError::InvalidValue("e2e|review"))?;
            Ok(GateCommand::Run {
                gate,
                run: run.ok_or(CliError::MissingValue("--run"))?,
            })
        }
        _ => Err(unknown("gate", verb)),
    }
}
