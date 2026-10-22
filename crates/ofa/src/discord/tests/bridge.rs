use super::*;
use crate::discord::bridge::{Status, start_for_test};
use std::time::Instant;

fn until(mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn the_bridge_goes_online_delivers_and_stops_on_a_rejected_token() {
    let (port, server) = serve(|mut socket| {
        open(&mut socket);
        socket.send(human("1", "2", "go")).unwrap();
        thread::sleep(Duration::from_millis(300));
        socket
            .close(Some(tungstenite::protocol::CloseFrame {
                code: 4004.into(),
                reason: "bad".into(),
            }))
            .unwrap();
        let _ = socket.read();
    });
    let bridge = start_for_test(token(), move || Ok(dial(port)));
    let mut got = Vec::new();
    assert!(until(|| {
        got.extend(bridge.drain());
        !got.is_empty()
    }));
    assert_eq!(got[0].text, "go");
    assert!(until(|| matches!(bridge.status(), Status::Failed(_))));
    server.join().unwrap();
}
