//! `db`: saved database connections. `list` is answered here from
//! `databases.toml`, never with a password; `open NAME` asks the running app
//! to open that connection's client in a new tab of the caller's window;
//! `test NAME` asks the database itself whether it answers, from here.
use super::{Args, CliError, unknown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbCommand {
    /// The saved connections: name, kind, and where each points.
    List,
    /// Open the connection named `name` (or with that id) in a new tab.
    Open { name: String },
    /// Whether the connection named `name` answers, with its saved password.
    Test { name: String },
}

pub(super) fn db(args: &mut Args) -> Result<DbCommand, CliError> {
    let Some(verb) = args.verb() else {
        return Ok(DbCommand::List);
    };
    Ok(match verb.to_str() {
        Some("list") => DbCommand::List,
        Some("open") => DbCommand::Open {
            name: args.words()?.ok_or(CliError::MissingArgument {
                command: "db open",
                what: "NAME",
            })?,
        },
        Some("test") => DbCommand::Test {
            name: args.words()?.ok_or(CliError::MissingArgument {
                command: "db test",
                what: "NAME",
            })?,
        },
        _ => return Err(unknown("db", verb)),
    })
}
