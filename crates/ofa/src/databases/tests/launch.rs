use super::*;
use crate::databases::launch::{env as environment, line};
use std::path::Path;

/// Every line is a fixed single-quoted `sh -c` script: nothing in it comes
/// from a connection, so no field can change what the shell runs.
#[test]
fn every_line_is_fixed_and_quoted_once() {
    for &kind in Kind::ALL {
        for run in [false, true] {
            let line = line(kind, run);
            assert!(
                line.starts_with("sh -c '") && line.ends_with('\''),
                "{line}"
            );
            assert_eq!(line.matches('\'').count(), 2, "{line}");
            assert_eq!(line.contains("OFA_DB_FILE"), run, "{line}");
        }
    }
}

#[test]
fn values_and_the_password_travel_in_the_environment() {
    let mut connection = postgres();
    connection.user = "a'b".into();
    let env = environment(&connection, Some("s3cr'et"), None);
    assert_eq!(env["PGUSER"], "a'b");
    assert_eq!(env["PGPASSWORD"], "s3cr'et");
    assert_eq!(env["PGPORT"], "5432");
    assert!(!env.contains_key("OFA_DB_FILE"));

    let mysql = Connection {
        kind: Kind::Mysql,
        ..postgres()
    };
    let env = environment(&mysql, Some("pw"), Some(Path::new("/tmp/q.sql")));
    assert_eq!(env["MYSQL_PWD"], "pw");
    assert_eq!(env["OFA_DB_PORT"], "3306");
    assert_eq!(env["OFA_DB_FILE"], "/tmp/q.sql");
    assert!(!env.contains_key("PGPASSWORD"));
}

/// `localhost` would otherwise reach MySQL's local socket and ignore the
/// port, and a bare database word could be read as an option.
#[test]
fn mysql_uses_tcp_and_names_the_database_as_an_option() {
    for run in [false, true] {
        let line = line(Kind::Mysql, run);
        assert!(line.contains("--protocol=TCP"), "{line}");
        assert!(line.contains("--database=\"$OFA_DB_NAME\""), "{line}");
    }
}
