#![allow(clippy::unwrap_used)]
use super::*;
use std::io::BufReader;
use std::time::Duration;

/// The next message, waiting at most a few seconds for it.
fn next(connection: &Connection) -> Incoming {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(message) = connection.try_recv() {
            return message;
        }
        assert!(Instant::now() < deadline, "no message arrived");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn requests_are_answered_and_the_server_can_speak_first() {
    let (client_reads, server_writes) = std::io::pipe().unwrap();
    let (server_reads, client_writes) = std::io::pipe().unwrap();
    let server = thread::spawn(move || {
        let mut input = BufReader::new(server_reads);
        let mut output = server_writes;
        transport::write(
            &mut output,
            &json!({"jsonrpc": "2.0", "method": "window/logMessage",
            "params": {"message": "hi"}}),
        )
        .unwrap();
        let request = transport::read(&mut input).unwrap().unwrap();
        assert_eq!(request["method"], "initialize");
        transport::write(
            &mut output,
            &json!({"jsonrpc": "2.0", "id": request["id"],
            "result": {"capabilities": {}}}),
        )
        .unwrap();
        let request = transport::read(&mut input).unwrap().unwrap();
        transport::write(
            &mut output,
            &json!({"jsonrpc": "2.0", "id": request["id"],
            "error": {"code": -32800, "message": "cancelled"}}),
        )
        .unwrap();
        transport::write(
            &mut output,
            &json!({"jsonrpc": "2.0", "id": "c1",
            "method": "workspace/configuration", "params": {"items": [{}]}}),
        )
        .unwrap();
    });
    let mut connection = Connection::over(client_reads, client_writes, None);
    assert!(
        matches!(next(&connection), Incoming::Notification { method, .. } if method == "window/logMessage")
    );
    let id = connection.request("initialize", json!({})).unwrap();
    let Incoming::Response {
        id: answered,
        result,
    } = next(&connection)
    else {
        panic!("not a response");
    };
    assert_eq!(answered, id);
    assert!(result.unwrap()["capabilities"].is_object());
    let second = connection
        .request("textDocument/definition", json!({}))
        .unwrap();
    assert_ne!(second, id);
    let Incoming::Response { result, .. } = next(&connection) else {
        panic!("not a response");
    };
    assert_eq!(result.unwrap_err().code, -32800);
    assert!(
        matches!(next(&connection), Incoming::Request { method, .. } if method == "workspace/configuration")
    );
    server.join().unwrap();
    assert!(
        matches!(next(&connection), Incoming::Closed(None)),
        "its output ended"
    );
}

#[test]
fn a_server_that_sends_garbage_closes_with_the_reason() {
    let (client_reads, mut server_writes) = std::io::pipe().unwrap();
    let (_server_reads, client_writes) = std::io::pipe().unwrap();
    server_writes
        .write_all(b"Content-Length: nope\r\n\r\n")
        .unwrap();
    drop(server_writes);
    let connection = Connection::over(client_reads, client_writes, None);
    assert!(matches!(
        next(&connection),
        Incoming::Closed(Some(Error::Header))
    ));
}

#[test]
fn messages_are_sorted_into_responses_notifications_and_requests() {
    assert!(classify(json!({"jsonrpc": "2.0"})).is_none());
    assert!(
        classify(json!({"id": "text", "result": 1})).is_none(),
        "ours are numbers"
    );
    assert!(matches!(
        classify(json!({"id": 3, "result": null})),
        Some(Incoming::Response {
            id: 3,
            result: Ok(Value::Null)
        })
    ));
}
