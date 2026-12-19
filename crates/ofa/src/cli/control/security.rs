//! `security`: the Dependabot alerts the running app's Security tab last
//! read. `--repo` names a checkout, whose origin remote names the repository.
use super::{Args, CliError, unknown};
use crate::security::Severity;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecurityCommand {
    /// The alerts of every repository read, or of the one `repo` checks
    /// out, at least as severe as `min_severity`.
    List {
        repo: Option<PathBuf>,
        min_severity: Option<Severity>,
    },
}

pub(super) fn security(args: &mut Args) -> Result<SecurityCommand, CliError> {
    // Options first, so their values are never taken for the verb.
    let repo = args.option("--repo")?.map(PathBuf::from);
    let min_severity = args
        .text_option("--min-severity")?
        .map(|word| Severity::parse(&word).ok_or(CliError::InvalidValue("--min-severity")))
        .transpose()?;
    let verb = args.verb();
    match verb.as_ref().map(|verb| verb.to_str()) {
        None | Some(Some("list")) => Ok(SecurityCommand::List { repo, min_severity }),
        _ => Err(unknown("security", verb.unwrap_or_default())),
    }
}
