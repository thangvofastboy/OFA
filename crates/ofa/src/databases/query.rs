//! Runs a connection's own client on this machine and reads what it prints
//! into a table: a check that the database answers, its tables and columns,
//! or the user's SQL. The client is started without a shell, the password
//! reaches it through its environment as in a tab (`launch::env`), and the
//! SQL goes in on stdin. Output, time and the error shown are bounded. Every
//! function here blocks: call them from a worker.
//!
//! This always runs here, even while the window shows a remote host, whose
//! tabs run the clients there.

use super::{Connection, Error, Kind, Result, launch};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// The most bytes of output read; the rest is drained and dropped.
const MAX_OUTPUT: usize = 4 << 20;
/// The most rows a table keeps, and characters a cell keeps.
const MAX_ROWS: usize = 1_000;
const MAX_CELL: usize = 500;
/// The most characters of the client's complaint shown.
const MAX_DETAIL: usize = 400;
/// The longest SQL sent; a query file larger than this is not one to run here.
pub(crate) const MAX_SQL: usize = 1 << 20;
const POLL: Duration = Duration::from_millis(25);
const PING_TIMEOUT: Duration = Duration::from_secs(10);
const TIMEOUT: Duration = Duration::from_secs(60);
/// How long the output may take to arrive once the client has exited. It is
/// already in the pipes then; one still open after this is held by a
/// program the query left running.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

/// What to ask a database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    /// Whether it answers at all.
    Ping,
    /// Its tables and their columns: schema, table, column, type.
    Schema,
    /// The user's SQL, or Redis commands, one per line.
    Sql(String),
}

/// What a request printed, as a table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Answer {
    pub(crate) columns: Vec<String>,
    pub(crate) rows: Vec<Vec<String>>,
    /// Rows or output were cut at their bound.
    pub(crate) truncated: bool,
    pub(crate) elapsed: Duration,
}

/// Asks `connection` for `request`, with its saved `password`. Blocks for at
/// most the request's time limit.
pub(crate) fn run(
    connection: &Connection,
    password: Option<&str>,
    request: &Request,
) -> Result<Answer> {
    let (sql, timeout) = match request {
        Request::Ping => (ping(connection.kind), PING_TIMEOUT),
        Request::Schema => (schema(connection.kind).ok_or(Error::NoSchema)?, TIMEOUT),
        Request::Sql(sql) => (sql.as_str(), TIMEOUT),
    };
    if sql.len() > MAX_SQL {
        return Err(Error::QueryTooLarge);
    }
    // sqlite3 makes a missing file, so a mistyped path would leave one behind.
    if let (true, Some(path)) = (connection.kind.is_file(), &connection.path)
        && !path.is_file()
    {
        return Err(Error::Read {
            path: path.clone(),
            source: std::io::ErrorKind::NotFound.into(),
        });
    }
    let started = Instant::now();
    let output = capture(connection, password, sql, timeout)?;
    let (columns, rows, truncated) = parse(connection.kind, &output.text);
    // redis-cli exits 0 on a refused connection or a wrong password.
    if connection.kind == Kind::Redis
        && *request == Request::Ping
        && rows != [vec!["PONG".to_owned()]]
    {
        let said = rows.first().and_then(|row| row.first()).cloned();
        return Err(Error::ClientFailed {
            client: "redis-cli",
            detail: said.unwrap_or(output.complaint),
        });
    }
    Ok(Answer {
        columns,
        rows,
        truncated: truncated || output.cut,
        elapsed: started.elapsed(),
    })
}

/// The smallest statement each kind answers.
fn ping(kind: Kind) -> &'static str {
    match kind {
        Kind::Redis => "PING\n",
        _ => "SELECT 1;\n",
    }
}

/// One fixed query per kind for its tables' columns, as schema, table,
/// column and type. Redis keeps keys, not tables.
fn schema(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Postgres => {
            "SELECT table_schema AS \"schema\", table_name AS \"table\", column_name AS \"column\", data_type AS \"type\" FROM information_schema.columns WHERE table_schema NOT IN ('pg_catalog', 'information_schema') ORDER BY table_schema, table_name, ordinal_position;\n"
        }
        Kind::Mysql => {
            "SELECT table_schema AS `schema`, table_name AS `table`, column_name AS `column`, column_type AS `type` FROM information_schema.columns WHERE table_schema = DATABASE() OR (DATABASE() IS NULL AND table_schema NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')) ORDER BY table_schema, table_name, ordinal_position;\n"
        }
        Kind::Sqlite => {
            "SELECT 'main' AS \"schema\", m.name AS \"table\", p.name AS \"column\", p.type AS \"type\" FROM sqlite_master m JOIN pragma_table_info(m.name) p WHERE m.type IN ('table', 'view') ORDER BY m.name, p.cid;\n"
        }
        Kind::Redis => return None,
    })
}

/// The first rows of `table` in `schema`, its names quoted for `kind`.
pub(crate) fn preview(kind: Kind, schema: &str, table: &str) -> Option<String> {
    let quote = |name: &str, mark: char| {
        let doubled = name.replace(mark, &format!("{mark}{mark}"));
        format!("{mark}{doubled}{mark}")
    };
    Some(match kind {
        Kind::Postgres => format!(
            "SELECT * FROM {}.{} LIMIT 100;",
            quote(schema, '"'),
            quote(table, '"')
        ),
        Kind::Mysql => format!(
            "SELECT * FROM {}.{} LIMIT 100;",
            quote(schema, '`'),
            quote(table, '`')
        ),
        Kind::Sqlite => format!("SELECT * FROM {} LIMIT 100;", quote(table, '"')),
        Kind::Redis => return None,
    })
}

/// The programs that are `kind`'s client, tried in order: MariaDB may
/// install only `mariadb`.
fn programs(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Mysql => &["mysql", "mariadb"],
        Kind::Postgres => &["psql"],
        Kind::Redis => &["redis-cli"],
        Kind::Sqlite => &["sqlite3"],
    }
}

/// The client's arguments for `connection`: no prompts, no startup files,
/// stop at the first error, and output this module can split.
pub(crate) fn args(connection: &Connection) -> Vec<String> {
    let port = connection
        .port()
        .map(|port| port.to_string())
        .unwrap_or_default();
    let mut args: Vec<String> = Vec::new();
    match connection.kind {
        // Host, port, user, database and password come from PG* variables.
        Kind::Postgres => {
            for arg in ["-X", "-q", "-w", "--csv", "-v", "ON_ERROR_STOP=1"] {
                args.push(arg.into());
            }
        }
        Kind::Mysql => {
            args.extend([
                "--batch".into(),
                "--protocol=TCP".into(),
                format!("--host={}", connection.host),
                format!("--port={port}"),
            ]);
            if !connection.user.is_empty() {
                args.push(format!("--user={}", connection.user));
            }
            if !connection.database.is_empty() {
                args.push(format!("--database={}", connection.database));
            }
        }
        Kind::Sqlite => {
            for arg in ["-bail", "-batch", "-csv", "-header"] {
                args.push(arg.into());
            }
            // An absolute path, so never read as an option.
            if let Some(path) = &connection.path {
                args.push(path.display().to_string());
            }
        }
        Kind::Redis => {
            args.extend(["--no-auth-warning".into(), "-e".into(), "-h".into()]);
            args.extend([connection.host.clone(), "-p".into(), port]);
            if !connection.user.is_empty() {
                args.extend(["--user".into(), connection.user.clone()]);
            }
            let number = if connection.database.is_empty() {
                "0".to_owned()
            } else {
                connection.database.clone()
            };
            args.extend(["-n".into(), number]);
        }
    }
    args
}

/// What a client printed, whether it was cut at [`MAX_OUTPUT`], and what
/// it printed on stderr, bounded.
struct Output {
    text: String,
    cut: bool,
    complaint: String,
}

/// Starts the client, writes `input`, and waits up to `timeout`. A client
/// that fails gives what it printed on stderr, else on stdout.
fn capture(
    connection: &Connection,
    password: Option<&str>,
    input: &str,
    timeout: Duration,
) -> Result<Output> {
    let kind = connection.kind;
    let mut started = None;
    let mut client = programs(kind).first().copied().unwrap_or_default();
    for &program in programs(kind) {
        let spawned = Command::new(program)
            .args(args(connection))
            .envs(launch::env(connection, password, None))
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        match spawned {
            Ok(child) => {
                started = Some(child);
                client = program;
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(source) => return Err(Error::Spawn(source)),
        }
    }
    let mut child = started.ok_or(Error::ClientMissing(client))?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Spawn(std::io::Error::other("missing pipe")));
    };
    // A writer thread, so a client that stops reading cannot block the wait.
    let input = input.to_owned();
    let writer = thread::spawn(move || stdin.write_all(input.as_bytes()));
    let (sender, receiver) = mpsc::channel();
    for (index, pipe) in [Box::new(stdout) as Box<dyn Read + Send>, Box::new(stderr)]
        .into_iter()
        .enumerate()
    {
        let sender = sender.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let mut pipe = pipe;
            let _ = pipe
                .by_ref()
                .take(MAX_OUTPUT as u64 + 1)
                .read_to_end(&mut bytes);
            let _ = sender.send((index, bytes));
            // Drained past the bound, so a chatty client is not stopped by a
            // closed pipe; the deadline still ends it.
            let _ = std::io::copy(&mut pipe, &mut std::io::sink());
        });
    }
    drop(sender);
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < timeout => thread::sleep(POLL),
            // Timed out, or the wait failed: neither leaves the client running.
            failed => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match failed {
                    Err(source) => Error::Spawn(source),
                    Ok(_) => Error::TimedOut,
                });
            }
        }
    };
    // Not joined: the client is gone, and a program it left running could
    // still hold stdin full. The write's result was never used.
    drop(writer);
    // Such a program, as psql's `\!` or sqlite3's `.shell` can start, may
    // also hold stdout and stderr open after the client exits.
    let deadline = Instant::now() + DRAIN_GRACE;
    let (mut out, mut err) = (None, None);
    while out.is_none() || err.is_none() {
        let left = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(left) {
            Ok((0, bytes)) => out = Some(bytes),
            Ok((_, bytes)) => err = Some(bytes),
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(Error::Held),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let (mut out, err) = (out.unwrap_or_default(), err.unwrap_or_default());
    if !status.success() {
        let err = String::from_utf8_lossy(&err);
        let out = String::from_utf8_lossy(&out);
        let said = if err.trim().is_empty() { out } else { err };
        let detail = clean(said.trim(), MAX_DETAIL);
        return Err(Error::ClientFailed {
            client,
            detail: if detail.is_empty() {
                status.to_string()
            } else {
                detail
            },
        });
    }
    let cut = out.len() > MAX_OUTPUT;
    out.truncate(MAX_OUTPUT);
    let complaint = clean(String::from_utf8_lossy(&err).trim(), MAX_DETAIL);
    // redis-cli also exits 0 when it never reached the server.
    if kind == Kind::Redis && out.iter().all(u8::is_ascii_whitespace) && !complaint.is_empty() {
        return Err(Error::ClientFailed {
            client,
            detail: complaint,
        });
    }
    Ok(Output {
        text: String::from_utf8_lossy(&out).into_owned(),
        cut,
        complaint,
    })
}

/// `kind`'s output as a header, rows, and whether rows were dropped.
pub(crate) fn parse(kind: Kind, text: &str) -> (Vec<String>, Vec<Vec<String>>, bool) {
    let records: Vec<Vec<String>> = match kind {
        Kind::Postgres | Kind::Sqlite => csv(text),
        Kind::Mysql => text
            .lines()
            .map(|line| line.split('\t').map(|raw| cell(&unescape(raw))).collect())
            .collect(),
        Kind::Redis => {
            let mut rows: Vec<Vec<String>> = vec![vec!["reply".to_owned()]];
            rows.extend(text.lines().map(|line| vec![cell(line)]));
            rows
        }
    };
    let mut records = records.into_iter();
    let Some(columns) = records.next() else {
        return (Vec::new(), Vec::new(), false);
    };
    let mut rows: Vec<Vec<String>> = records.by_ref().take(MAX_ROWS).collect();
    let truncated = records.next().is_some();
    rows.shrink_to_fit();
    (columns, rows, truncated)
}

/// RFC 4180 records, as psql and sqlite3 write them: a field with a comma,
/// quote or line break is quoted, and a quote in it doubled.
// shortcut: several result sets arrive one after another, so the later ones'
// headers and rows show as rows of the first; split them when a file of
// several SELECTs needs its own tables.
fn csv(text: &str) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            (true, '"') => quoted = false,
            (true, c) => field.push(c),
            (false, '"') if field.is_empty() => quoted = true,
            (false, ',') => record.push(cell(&std::mem::take(&mut field))),
            (false, '\r') if chars.peek() == Some(&'\n') => {}
            (false, '\n') => {
                record.push(cell(&std::mem::take(&mut field)));
                records.push(std::mem::take(&mut record));
            }
            (false, c) => field.push(c),
        }
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(cell(&field));
        records.push(record);
    }
    records
}

/// `mysql --batch` writes a tab, newline, backslash and NUL in a cell as
/// `\t`, `\n`, `\\` and `\0`.
fn unescape(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => text.push('\t'),
            Some('n') => text.push('\n'),
            Some('0') => text.push('\0'),
            Some(other) => text.push(other),
            None => text.push('\\'),
        }
    }
    text
}

/// A cell as one bounded line.
fn cell(raw: &str) -> String {
    clean(raw, MAX_CELL)
}

/// `raw` with each control character a space, at most `max` characters,
/// and `…` where it was cut.
fn clean(raw: &str, max: usize) -> String {
    let mut text: String = raw
        .chars()
        .take(max)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if raw.chars().nth(max).is_some() {
        text.push('…');
    }
    text
}

/// A [`Request::Schema`] answer as one row per table, its name and its
/// columns with their types, and each row's schema and table for
/// [`preview`]. The answer's rows come ordered by schema and table.
pub(crate) fn tables(answer: Answer) -> (Answer, Vec<(String, String)>) {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut targets: Vec<(String, String)> = Vec::new();
    for row in &answer.rows {
        let [schema, table, column, kind] = row.as_slice() else {
            continue;
        };
        let column = if kind.is_empty() {
            column.clone()
        } else {
            format!("{column} {kind}")
        };
        if targets.last() == Some(&(schema.clone(), table.clone())) {
            if let Some(columns) = rows.last_mut().and_then(|row| row.get_mut(1)) {
                columns.push_str(", ");
                columns.push_str(&column);
            }
            continue;
        }
        // SQLite's one schema is not worth its name.
        let name = if schema == "main" {
            table.clone()
        } else {
            format!("{schema}.{table}")
        };
        rows.push(vec![name, column]);
        targets.push((schema.clone(), table.clone()));
    }
    let answer = Answer {
        columns: vec!["table".to_owned(), "columns".to_owned()],
        rows,
        ..answer
    };
    (answer, targets)
}
