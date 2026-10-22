use super::*;
use crate::discord::{Error, gateway::session, wire::Inbound};
use std::sync::atomic::AtomicBool;

#[test]
fn a_session_identifies_delivers_people_and_beats() {
    let (port, server) = serve(|mut socket| {
        let identify = open(&mut socket);
        assert_eq!(identify["op"], 2);
        socket.send(human("1", "2", "hello agent")).unwrap();
        // The client's heartbeat comes within the interval; answer it.
        loop {
            let Message::Text(text) = socket.read().unwrap() else {
                continue;
            };
            if serde_json::from_str::<Value>(&text).unwrap()["op"] == 1 {
                break;
            }
        }
        socket.send(frame(11, None, json!(null))).unwrap();
        socket
            .close(Some(tungstenite::protocol::CloseFrame {
                code: 4004.into(),
                reason: "bad token".into(),
            }))
            .unwrap();
        let _ = socket.read();
    });
    let mut readied = 0;
    let mut got: Vec<Inbound> = Vec::new();
    let result = session(
        &mut dial(port),
        &token(),
        &AtomicBool::new(false),
        || readied += 1,
        |message| got.push(message),
    );
    server.join().unwrap();
    assert!(matches!(result, Err(Error::Rejected { code: 4004 })));
    assert_eq!(readied, 1);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].text, "hello agent");
}

#[test]
fn a_missing_heartbeat_ack_reconnects() {
    let (port, server) = serve(|mut socket| {
        open(&mut socket);
        // Never acknowledge: read until the client gives up and drops.
        while socket.read().is_ok() {}
    });
    let result = session(
        &mut dial(port),
        &token(),
        &AtomicBool::new(false),
        || {},
        |_| {},
    );
    assert!(matches!(result, Err(Error::Reconnect)));
    server.join().unwrap();
}

#[test]
fn stop_ends_the_session_cleanly() {
    // Stopped before hello: the client closes without identifying.
    let (port, server) = serve(|mut socket| while socket.read().is_ok() {});
    let stop = AtomicBool::new(true);
    assert!(session(&mut dial(port), &token(), &stop, || {}, |_| {}).is_ok());
    server.join().unwrap();
}
