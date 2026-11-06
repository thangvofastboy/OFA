//! What a connection's terminal tab runs. Each kind has one fixed line, typed
//! into the new tab's shell; every value it needs, the password included,
//! reaches it through the tab's environment, so nothing a person typed is
//! ever part of a shell line. The lines are single-quoted `sh -c` scripts, so
//! they mean the same in sh, bash, zsh and fish.

use super::{Connection, Kind};
use std::{collections::BTreeMap, path::Path};

/// The line that opens `kind`'s client, interactive, or with `file` fed in
/// when `run`. The shell stays after the client ends, so a run's output does.
pub(crate) const fn line(kind: Kind, run: bool) -> &'static str {
    match (kind, run) {
        // psql reads PGHOST, PGPORT, PGUSER, PGDATABASE and PGPASSWORD itself.
        (Kind::Postgres, false) => "sh -c 'psql'",
        (Kind::Postgres, true) => "sh -c 'psql -f \"$OFA_DB_FILE\"'",
        // MariaDB installs `mariadb` and may leave `mysql` out; MYSQL_PWD is
        // read by both. TCP, so `localhost` honours the port instead of the
        // local socket, and the database as an option, never a bare word.
        (Kind::Mysql, false) => {
            "sh -c 'c=mysql; command -v mysql >/dev/null || c=mariadb; \"$c\" --protocol=TCP --host=\"$OFA_DB_HOST\" --port=\"$OFA_DB_PORT\" ${OFA_DB_USER:+--user=\"$OFA_DB_USER\"} ${OFA_DB_NAME:+--database=\"$OFA_DB_NAME\"}'"
        }
        (Kind::Mysql, true) => {
            "sh -c 'c=mysql; command -v mysql >/dev/null || c=mariadb; \"$c\" --table --protocol=TCP --host=\"$OFA_DB_HOST\" --port=\"$OFA_DB_PORT\" ${OFA_DB_USER:+--user=\"$OFA_DB_USER\"} ${OFA_DB_NAME:+--database=\"$OFA_DB_NAME\"} < \"$OFA_DB_FILE\"'"
        }
        (Kind::Sqlite, false) => "sh -c 'sqlite3 \"$OFA_DB_PATH\"'",
        (Kind::Sqlite, true) => {
            "sh -c 'sqlite3 -header -column \"$OFA_DB_PATH\" < \"$OFA_DB_FILE\"'"
        }
        // redis-cli reads REDISCLI_AUTH itself.
        (Kind::Redis, false) => {
            "sh -c 'redis-cli -h \"$OFA_DB_HOST\" -p \"$OFA_DB_PORT\" ${OFA_DB_USER:+--user \"$OFA_DB_USER\"} -n \"${OFA_DB_NAME:-0}\"'"
        }
        (Kind::Redis, true) => {
            "sh -c 'redis-cli -h \"$OFA_DB_HOST\" -p \"$OFA_DB_PORT\" ${OFA_DB_USER:+--user \"$OFA_DB_USER\"} -n \"${OFA_DB_NAME:-0}\" < \"$OFA_DB_FILE\"'"
        }
    }
}

/// The environment `line` reads for `connection`, with `password` and the
/// file a run feeds in.
pub(crate) fn env(
    connection: &Connection,
    password: Option<&str>,
    file: Option<&Path>,
) -> BTreeMap<&'static str, String> {
    let mut env = BTreeMap::new();
    let port = connection
        .port()
        .map(|port| port.to_string())
        .unwrap_or_default();
    match connection.kind {
        Kind::Postgres => {
            env.insert("PGHOST", connection.host.clone());
            env.insert("PGPORT", port);
            if !connection.user.is_empty() {
                env.insert("PGUSER", connection.user.clone());
            }
            if !connection.database.is_empty() {
                env.insert("PGDATABASE", connection.database.clone());
            }
            if let Some(password) = password {
                env.insert("PGPASSWORD", password.to_owned());
            }
        }
        Kind::Mysql | Kind::Redis => {
            env.insert("OFA_DB_HOST", connection.host.clone());
            env.insert("OFA_DB_PORT", port);
            env.insert("OFA_DB_USER", connection.user.clone());
            env.insert("OFA_DB_NAME", connection.database.clone());
            if let Some(password) = password {
                let name = if connection.kind == Kind::Mysql {
                    "MYSQL_PWD"
                } else {
                    "REDISCLI_AUTH"
                };
                env.insert(name, password.to_owned());
            }
        }
        Kind::Sqlite => {
            let path = connection
                .path
                .as_ref()
                .map(|path| path.display().to_string());
            env.insert("OFA_DB_PATH", path.unwrap_or_default());
        }
    }
    if let Some(file) = file {
        env.insert("OFA_DB_FILE", file.display().to_string());
    }
    env
}
