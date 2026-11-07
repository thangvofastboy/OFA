use super::*;

#[test]
fn a_connection_with_plain_fields_is_kept() {
    postgres().validate().unwrap();
    let sqlite = Connection {
        kind: Kind::Sqlite,
        host: String::new(),
        path: Some("/home/me/app.db".into()),
        ..postgres()
    };
    sqlite.validate().unwrap();
}

#[test]
fn control_characters_and_option_like_hosts_are_refused() {
    let refused = |connection: Connection, field: &str| match connection.validate() {
        Err(Error::Invalid { field: found }) => assert_eq!(found, field),
        other => panic!("{field}: {other:?}"),
    };
    refused(
        Connection {
            host: "-oProxyCommand=x".into(),
            ..postgres()
        },
        "host",
    );
    refused(
        Connection {
            host: "db host".into(),
            ..postgres()
        },
        "host",
    );
    refused(
        Connection {
            host: "db'; rm".into(),
            ..postgres()
        },
        "host",
    );
    refused(
        Connection {
            user: "app\nrm -rf".into(),
            ..postgres()
        },
        "user",
    );
    refused(
        Connection {
            name: "  ".into(),
            ..postgres()
        },
        "name",
    );
    refused(
        Connection {
            id: "../etc".into(),
            ..postgres()
        },
        "id",
    );
    refused(
        Connection {
            port: Some(0),
            ..postgres()
        },
        "port",
    );
    refused(
        Connection {
            kind: Kind::Redis,
            database: "main".into(),
            ..postgres()
        },
        "database",
    );
    let relative = Connection {
        kind: Kind::Sqlite,
        path: Some("app.db".into()),
        ..postgres()
    };
    refused(relative, "path");
}

#[test]
fn ids_come_from_names_as_folder_names() {
    assert_eq!(id_from("App (dev)"), "app-dev");
    assert_eq!(id_from("Đơn hàng"), "n-h-ng");
    assert_eq!(id_from("!!!"), "db");
    assert!(valid_id(&id_from(&"x".repeat(200))));
}

#[test]
fn the_summary_reads_like_a_connection_string() {
    assert_eq!(postgres().summary(), "app@localhost:5432/app_dev");
    let redis = Connection {
        kind: Kind::Redis,
        user: String::new(),
        database: String::new(),
        ..postgres()
    };
    assert_eq!(redis.summary(), "localhost:6379");
}
