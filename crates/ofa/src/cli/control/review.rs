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
    /// Open the review of the caller's workspace's changes, compared with
    /// what `shows` names.
    Open {
        shows: ReviewShows,
        /// A checkout whose workspace to open the review in.
        repo: Option<PathBuf>,
    },
    /// Record a verdict on a run, as the policy allows the caller.
    Verdict {
        verdict: Verdict,
        run: String,
        /// A checkout whose repository the run must belong to.
        repo: Option<PathBuf>,
        note: Option<String>,
    },
}

/// What `review open` compares the working tree with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ReviewShows {
    /// The scope the review already shows: uncommitted changes at first.
    #[default]
    Kept,
    /// `--against REV`: a branch, tag, or commit, uncommitted work included.
    Against(String),
    /// `--commit REV`: that commit's own changes.
    Commit(String),
}

/// `--against` or `--commit`, at most one, each a revision Git may be asked
/// about.
fn shows(against: Option<String>, commit: Option<String>) -> Result<ReviewShows, CliError> {
    let valid = |text: String, flag| {
        crate::review::Revision::parse(&text)
            .map(|revision| revision.to_string())
            .map_err(|_| CliError::InvalidValue(flag))
    };
    match (against, commit) {
        (None, None) => Ok(ReviewShows::Kept),
        (Some(against), None) => valid(against, "--against").map(ReviewShows::Against),
        (None, Some(commit)) => valid(commit, "--commit").map(ReviewShows::Commit),
        (Some(_), Some(_)) => Err(CliError::InvalidValue("--against with --commit")),
    }
}

pub(super) fn review(args: &mut Args) -> Result<ReviewCommand, CliError> {
    // Options first, so `--run ID` is never taken for the verdict.
    let run = args.text_option("--run")?;
    let repo = args.option("--repo")?.map(PathBuf::from);
    let note = args.text_option("--note")?;
    let against = args.text_option("--against")?;
    let commit = args.text_option("--commit")?;
    let Some(verb) = args.verb() else {
        return open_only(run, note).and(
            shows(against, commit).map(|shows| ReviewCommand::Open { shows, repo }),
        );
    };
    match verb.to_str() {
        Some("open") => open_only(run, note)
            .and(shows(against, commit).map(|shows| ReviewCommand::Open { shows, repo })),
        Some("verdict") if against.is_some() || commit.is_some() => {
            let flag = if against.is_some() {
                "--against"
            } else {
                "--commit"
            };
            Err(CliError::UnknownOption(flag.into()))
        }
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

/// `review [open]` takes none of the verdict's options except `--repo`.
fn open_only(run: Option<String>, note: Option<String>) -> Result<(), CliError> {
    let flag = [run.map(|_| "--run"), note.map(|_| "--note")]
        .into_iter()
        .flatten()
        .next();
    match flag {
        Some(flag) => Err(CliError::UnknownOption(flag.into())),
        None => Ok(()),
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
