//! `db`: `list` reads `databases.toml` here, whether or not OFA runs, and
//! never prints a password; `open` finds the connection by name here, so a
//! missing one exits as not found, and sends the app only its id. `test`
//! runs the connection's client here, as the Databases panel does.
use super::Output;
use crate::{
    cli::control::DbCommand,
    control::ErrorCode,
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
    databases::{Connection, query, secret, store},
};

pub(in crate::control::client) fn db(
    command: DbCommand,
    context: &Context,
) -> crate::Result<Output> {
    let connections = store::load(&store::path()?)?;
    match command {
        DbCommand::List => {
            let text = if connections.is_empty() {
                "No database connections are saved. Add one in OFA's Databases panel.".to_owned()
            } else {
                connections
                    .iter()
                    .map(|connection| {
                        format!(
                            "{}\t{}\t{}",
                            connection.name,
                            connection.kind.label(),
                            connection.summary()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Output::data(text, &connections)
        }
        DbCommand::Open { name } => {
            let id = found(&connections, &name)?.id.clone();
            context.act(Request::Work, WorkOp::DbOpen { id })
        }
        DbCommand::Test { name } => {
            let connection = found(&connections, &name)?;
            // A keyring that cannot be read leaves the client without one;
            // a database that needs it says so.
            let password = secret::get(&connection.id).ok().flatten();
            let answer = query::run(connection, password.as_deref(), &query::Request::Ping)?;
            let ms = answer.elapsed.as_millis();
            Output::data(
                format!("{} answered in {ms} ms", connection.name),
                &serde_json::json!({ "name": connection.name, "ms": ms }),
            )
        }
    }
}

/// [`find`], or a not-found refusal naming `name`.
fn found<'a>(connections: &'a [Connection], name: &str) -> crate::Result<&'a Connection> {
    find(connections, name).ok_or_else(|| crate::Error::ControlRejected {
        code: ErrorCode::NotFound,
        message: format!("No database connection is named {name:?}; see `ofa db list`."),
    })
}

/// The connection with this id, else this name, ignoring case.
fn find<'a>(connections: &'a [Connection], name: &str) -> Option<&'a Connection> {
    connections
        .iter()
        .find(|connection| connection.id == name)
        .or_else(|| {
            connections
                .iter()
                .find(|connection| connection.name.trim().eq_ignore_ascii_case(name.trim()))
        })
}
