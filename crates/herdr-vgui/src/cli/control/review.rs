//! `review` and `budget`: the review of the uncommitted changes, a
//! reviewer's verdict on a run, and the active company's spend against its
//! budgets.
use super::{Args, CliError, unknown};
use crate::policy::Verdict;
use std::path::PathBuf;

/// The longest note a verdict carries, in characters.
pub const MAX_NOTE: usize = 2000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewCommand {
    /// Open the review of the caller's workspace's uncommitted changes.
    Open,
    /// Record a verdict on a run, as the policy allows the caller.
    Verdict {
        verdict: Verdict,
        run: String,
        /// A checkout whose repository the run must belong to.
        repo: Option<PathBuf>,
        note: Option<String>,
    },
}

pub(super) fn review(args: &mut Args) -> Result<ReviewCommand, CliError> {
    // Options first, so `--run ID` is never taken for the verdict.
    let run = args.text_option("--run")?;
    let repo = args.option("--repo")?.map(PathBuf::from);
    let note = args.text_option("--note")?;
    let Some(verb) = args.verb() else {
        return open_only(run, repo, note);
    };
    match verb.to_str() {
        Some("open") => open_only(run, repo, note),
        Some("verdict") => {
            let verdict = args
                .verb()
                .and_then(|word| word.to_str().and_then(Verdict::parse))
                .ok_or(CliError::InvalidValue("approve|changes|ready"))?;
            let run = run.ok_or(CliError::MissingValue("--run")).and_then(|run| {
                Some(run)
                    .filter(|run| run.chars().count() <= crate::ledger::MAX_RUN_CHARS)
                    .ok_or(CliError::InvalidValue("--run"))
            })?;
            let note = note
                .map(|note| {
                    Some(note)
                        .filter(|note| note.chars().count() <= MAX_NOTE)
                        .ok_or(CliError::InvalidValue("--note"))
                })
                .transpose()?;
            Ok(ReviewCommand::Verdict {
                verdict,
                run,
                repo,
                note,
            })
        }
        _ => Err(unknown("review", verb)),
    }
}

/// `review [open]` takes none of the verdict's options.
fn open_only(
    run: Option<String>,
    repo: Option<PathBuf>,
    note: Option<String>,
) -> Result<ReviewCommand, CliError> {
    let flag = [
        run.map(|_| "--run"),
        repo.map(|_| "--repo"),
        note.map(|_| "--note"),
    ]
    .into_iter()
    .flatten()
    .next();
    match flag {
        Some(flag) => Err(CliError::UnknownOption(flag.into())),
        None => Ok(ReviewCommand::Open),
    }
}

/// `budget [status]`.
pub(super) fn budget(args: &mut Args) -> Result<(), CliError> {
    match args.verb() {
        None => Ok(()),
        Some(verb) if verb == "status" => Ok(()),
        Some(verb) => Err(unknown("budget", verb)),
    }
}
