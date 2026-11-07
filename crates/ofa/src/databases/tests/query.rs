use super::postgres;
use crate::databases::{
    Connection, Error, Kind,
    query::{Request, args, parse, preview, run},
};

#[test]
fn csv_keeps_quotes_commas_and_line_breaks_inside_a_cell() {
    let text = "id,name\n1,\"a\"\"b,c\nd\"\n2,\n";
    let (columns, rows, truncated) = parse(Kind::Postgres, text);
    assert_eq!(columns, ["id", "name"]);
    // A line break in a cell shows as a space: a cell is one line.
    assert_eq!(rows, [vec!["1", "a\"b,c d"], vec!["2", ""]]);
    assert!(!truncated);
}

#[test]
fn mysql_batch_cells_are_unescaped() {
    let (columns, rows, _) = parse(Kind::Mysql, "a\tb\nx\\ty\tback\\\\slash\n");
    assert_eq!(columns, ["a", "b"]);
    assert_eq!(rows, [vec!["x y", "back\\slash"]]);
}

#[test]
fn redis_replies_are_one_column_and_rows_are_bounded() {
    let (columns, rows, truncated) = parse(Kind::Redis, "PONG\n");
    assert_eq!(columns, ["reply"]);
    assert_eq!(rows, [vec!["PONG"]]);
    assert!(!truncated);
    let many: String = (0..1_005).map(|n| format!("{n}\n")).collect();
    let (_, rows, truncated) = parse(Kind::Sqlite, &format!("n\n{many}"));
    assert_eq!(rows.len(), 1_000);
    assert!(truncated);
}

#[test]
fn no_output_is_an_empty_table() {
    assert_eq!(parse(Kind::Postgres, ""), (Vec::new(), Vec::new(), false));
}

#[test]
fn values_reach_the_client_as_options_never_as_bare_words() {
    let mysql = Connection {
        kind: Kind::Mysql,
        database: "shop".into(),
        ..postgres()
    };
    let mysql_args = args(&mysql);
    assert!(mysql_args.contains(&"--host=localhost".to_owned()));
    assert!(mysql_args.contains(&"--port=3306".to_owned()));
    assert!(mysql_args.contains(&"--database=shop".to_owned()));
    // psql reads everything from its environment.
    assert!(
        !args(&postgres())
            .iter()
            .any(|arg| arg.contains("localhost"))
    );
}

#[test]
fn previews_quote_names_for_their_kind() {
    assert_eq!(
        preview(Kind::Postgres, "public", "we\"ird").unwrap(),
        "SELECT * FROM \"public\".\"we\"\"ird\" LIMIT 100;"
    );
    assert_eq!(
        preview(Kind::Mysql, "shop", "a`b").unwrap(),
        "SELECT * FROM `shop`.`a``b` LIMIT 100;"
    );
    assert!(preview(Kind::Redis, "", "").is_none());
}

#[test]
fn redis_has_no_schema_and_a_missing_sqlite_file_is_not_made() {
    let redis = Connection {
        kind: Kind::Redis,
        ..postgres()
    };
    assert!(matches!(
        run(&redis, None, &Request::Schema),
        Err(Error::NoSchema)
    ));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("missing.db");
    let sqlite = Connection {
        kind: Kind::Sqlite,
        path: Some(path.clone()),
        ..postgres()
    };
    assert!(matches!(
        run(&sqlite, None, &Request::Ping),
        Err(Error::Read { .. })
    ));
    assert!(!path.exists());
}

/// Runs against the real `sqlite3` when it is installed.
#[test]
fn sqlite_answers_a_query_and_its_schema() {
    if std::process::Command::new("sqlite3")
        .arg("-version")
        .output()
        .is_err()
    {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("app.db");
    std::fs::File::create(&path).unwrap();
    let sqlite = Connection {
        kind: Kind::Sqlite,
        path: Some(path),
        ..postgres()
    };
    let sql = "CREATE TABLE notes(id INTEGER, body TEXT); INSERT INTO notes VALUES (1, 'a,\"b\"'); SELECT * FROM notes;";
    let answer = run(&sqlite, None, &Request::Sql(sql.into())).unwrap();
    assert_eq!(answer.columns, ["id", "body"]);
    assert_eq!(answer.rows, [vec!["1", "a,\"b\""]]);
    let schema = run(&sqlite, None, &Request::Schema).unwrap();
    assert_eq!(schema.columns, ["schema", "table", "column", "type"]);
    assert_eq!(schema.rows[1], ["main", "notes", "body", "TEXT"]);
    let failed = run(&sqlite, None, &Request::Sql("SELEC nope;".into()));
    assert!(matches!(
        failed,
        Err(Error::ClientFailed {
            client: "sqlite3",
            ..
        })
    ));
}

#[test]
fn schema_rows_group_into_one_row_per_table() {
    use crate::databases::query::{Answer, tables};
    let row = |schema: &str, table: &str, column: &str, kind: &str| {
        vec![schema.into(), table.into(), column.into(), kind.into()]
    };
    let answer = Answer {
        rows: vec![
            row("public", "users", "id", "integer"),
            row("public", "users", "name", "text"),
            row("main", "notes", "body", ""),
        ],
        ..Answer::default()
    };
    let (grouped, targets) = tables(answer);
    assert_eq!(
        grouped.rows,
        [
            vec!["public.users", "id integer, name text"],
            vec!["notes", "body"]
        ]
    );
    assert_eq!(targets[1], ("main".to_owned(), "notes".to_owned()));
}

/// redis-cli exits 0 when it reaches no server; the check still fails.
#[test]
fn an_unreachable_redis_does_not_pass_its_check() {
    if std::process::Command::new("redis-cli")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let redis = Connection {
        kind: Kind::Redis,
        host: "127.0.0.1".into(),
        port: Some(1),
        user: String::new(),
        database: String::new(),
        ..postgres()
    };
    assert!(matches!(
        run(&redis, None, &Request::Ping),
        Err(Error::ClientFailed {
            client: "redis-cli",
            ..
        })
    ));
}

/// A program the query leaves running in the background keeps the client's
/// output open; the run gives up after a short grace instead of waiting for
/// it. Needs the real `sqlite3` and a Unix shell.
#[cfg(unix)]
#[test]
fn a_program_left_holding_the_output_does_not_hang_the_run() {
    if std::process::Command::new("sqlite3")
        .arg("-version")
        .output()
        .is_err()
    {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("app.db");
    std::fs::File::create(&path).unwrap();
    let sqlite = Connection {
        kind: Kind::Sqlite,
        path: Some(path),
        ..postgres()
    };
    let started = std::time::Instant::now();
    let sql = ".shell sleep 4 &\nSELECT 1;";
    let held = run(&sqlite, None, &Request::Sql(sql.into()));
    assert!(matches!(held, Err(Error::Held)), "{held:?}");
    assert!(started.elapsed() < std::time::Duration::from_secs(4));
}
