//! `db`: `list` reads `databases.toml` here, whether or not OFA runs, and
//! never prints a password; `open` finds the connection here, so the app
//! reads no file on its UI thread, and asks the app to open its tab.
use super::Output;
use crate::{
    cli::control::DbCommand,
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
    databases::{Connection, Error, store},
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
            let connection = find(&connections, &name).ok_or(Error::NotFound(name))?;
            context.act(
                Request::Work,
                WorkOp::DbOpen {
                    connection: Box::new(connection.clone()),
                },
            )
        }
    }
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
