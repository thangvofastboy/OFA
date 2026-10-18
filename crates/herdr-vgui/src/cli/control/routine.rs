//! `routine`: a company's scheduled routines. `list` is answered here from
//! the company files and the ledger; `run` asks the running app to open the
//! routine's dispatch dialog, which the user confirms.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoutineCommand {
    /// The routines of a company, the chosen one without a slug, with when
    /// each last ran and runs next.
    List { company: Option<String> },
    /// Open the routine's filled-in dispatch dialog in the app.
    Run {
        name: String,
        company: Option<String>,
    },
}

pub(super) fn routine(args: &mut Args) -> Result<RoutineCommand, CliError> {
    // Options first, so `--company SLUG` is never taken for the name.
    let company = args.text_option("--company")?;
    let Some(verb) = args.verb() else {
        return Ok(RoutineCommand::List { company });
    };
    Ok(match verb.to_str() {
        Some("list") => RoutineCommand::List { company },
        Some("run") => RoutineCommand::Run {
            name: args.words()?.ok_or(CliError::MissingArgument {
                command: "routine run",
                what: "NAME",
            })?,
            company,
        },
        _ => return Err(unknown("routine", verb)),
    })
}
