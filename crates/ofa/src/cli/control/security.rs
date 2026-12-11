//! `security`: open Dependabot alerts from the app's last read.

use super::{Args, CliError, unknown};
use crate::security::model::Severity;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecurityCommand {
    List {
        repo: Option<String>,
        min_severity: Option<String>,
    },
}

pub(super) fn security(args: &mut Args) -> Result<SecurityCommand, CliError> {
    let repo = args.text_option("--repo")?;
    let min_severity = args.text_option("--min-severity")?;
    if let Some(level) = &min_severity
        && Severity::parse(level).is_none()
    {
        return Err(CliError::InvalidValue("--min-severity"));
    }
    match args.verb() {
        None => {}
        Some(verb) if verb.to_str() == Some("list") => {}
        Some(verb) => return Err(unknown("security", verb)),
    }
    Ok(SecurityCommand::List { repo, min_severity })
}
