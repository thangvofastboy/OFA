#![allow(clippy::unwrap_used)]

use super::*;

mod files;
mod history;
mod launch;
mod query;
mod store;
mod validate;

/// A valid PostgreSQL connection to start a test from.
pub(super) fn postgres() -> Connection {
    Connection {
        id: "app".into(),
        name: "App".into(),
        kind: Kind::Postgres,
        host: "localhost".into(),
        port: None,
        user: "app".into(),
        database: "app_dev".into(),
        path: None,
    }
}
