//! `guard`: the optional pre-push guard of agent worktrees. `status` lists
//! where it stands in a repository's worktrees; `check-push` is what the
//! managed hook runs, with Git's ref lines on standard input. Both run here,
//! without the app.
use super::{Args, CliError, unknown};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuardCommand {
    /// The guard of each linked worktree of a repository.
    Status {
        /// A checkout of the repository; the current directory's without.
        repo: Option<PathBuf>,
    },
    /// Weigh a push for the run a managed hook guards.
    CheckPush {
        /// The `guard.json` beside the hook.
        config: PathBuf,
    },
}

pub(super) fn guard(args: &mut Args) -> Result<GuardCommand, CliError> {
    // Options first, so a path is never taken for the verb.
    let repo = args.option("--repo")?.map(PathBuf::from);
    let config = args.option("--config")?.map(PathBuf::from);
    let verb = args.verb();
    match verb.as_ref().map(|verb| verb.to_str()) {
        None | Some(Some("status")) => {
            if config.is_some() {
                return Err(CliError::UnknownOption("--config".into()));
            }
            Ok(GuardCommand::Status { repo })
        }
        Some(Some("check-push")) => {
            if repo.is_some() {
                return Err(CliError::UnknownOption("--repo".into()));
            }
            Ok(GuardCommand::CheckPush {
                config: config.ok_or(CliError::MissingValue("--config"))?,
            })
        }
        _ => Err(unknown("guard", verb.unwrap_or_default())),
    }
}
