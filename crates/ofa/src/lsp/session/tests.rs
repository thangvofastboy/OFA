#![allow(clippy::unwrap_used)]
use super::*;
use crate::lsp::transport;
use std::io::BufReader;

/// A session over pipes, with the server's ends: what it reads and writes.
fn session() -> (Session, BufReader<std::io::PipeReader>, std::io::PipeWriter) {
    let (client_reads, server_writes) = std::io::pipe().unwrap();
    let (server_reads, client_writes) = std::io::pipe().unwrap();
    let connection = Connection::over(client_reads, client_writes, None);
    let root = std::env::temp_dir();
    let session = Session::start(connection, &root).unwrap();
    (session, BufReader::new(server_reads), server_writes)
}

fn tab() -> TabId {
    TabId::test(7)
}

#[test]
fn a_document_opens_once_then_changes_whole_and_closes() {
    let (mut session, mut server, _output) = session();
    let initialize = transport::read(&mut server).unwrap().unwrap();
    assert_eq!(initialize["method"], "initialize");
    assert_eq!(
        initialize["params"]["capabilities"]["general"]["positionEncodings"][0],
        "utf-8"
    );
    session.initialized(&serde_json::json!({"capabilities": {
        "positionEncoding": "utf-8", "documentFormattingProvider": true}}));
    assert_eq!(session.phase, Phase::Ready);
    assert!(session.formats);
    assert_eq!(session.encoding, Encoding::Utf8);
    assert_eq!(
        transport::read(&mut server).unwrap().unwrap()["method"],
        "initialized"
    );

    let now = Instant::now();
    session.adopt(tab(), "file:///a.rs".into(), "rust");
    assert!(session.wants(tab(), 1, now, false), "never sent");
    session.sync(tab(), 1, "fn a() {}", now);
    let open = transport::read(&mut server).unwrap().unwrap();
    assert_eq!(open["method"], "textDocument/didOpen");
    assert_eq!(open["params"]["textDocument"]["languageId"], "rust");
    assert!(!session.wants(tab(), 1, now, true), "already sent");
    // A change waits out the throttle unless a request needs it.
    assert!(!session.wants(tab(), 2, now, false));
    assert!(session.wants(tab(), 2, now, true));
    session.sync(tab(), 2, "fn b() {}", now + SYNC_EVERY);
    let change = transport::read(&mut server).unwrap().unwrap();
    assert_eq!(change["method"], "textDocument/didChange");
    assert_eq!(change["params"]["textDocument"]["version"], 2);
    assert_eq!(change["params"]["contentChanges"][0]["text"], "fn b() {}");
    assert_eq!(session.tab_of("file:///a.rs"), Some(tab()));
    session.close(tab(), now);
    assert_eq!(
        transport::read(&mut server).unwrap().unwrap()["method"],
        "textDocument/didClose"
    );
    assert!(session.idle_since.is_some());
}

#[test]
fn requests_wait_for_ready_and_late_formats_are_given_up() {
    let (mut session, _server, _output) = session();
    let asked = Instant::now();
    let format = Pending::Format {
        tab: tab(),
        revision: 1,
        save: true,
        asked,
    };
    assert!(
        matches!(
            session.ask("textDocument/formatting", Value::Null, format),
            Err(Error::Busy)
        ),
        "not ready yet"
    );
    session.phase = Phase::Ready;
    session
        .ask("textDocument/formatting", Value::Null, format)
        .unwrap();
    assert!(session.overdue_formats(asked).is_empty());
    assert_eq!(session.overdue_formats(asked + FORMAT_WAIT), [format]);
    assert!(
        session.overdue_formats(asked + FORMAT_WAIT).is_empty(),
        "taken once"
    );
}
