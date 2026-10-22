//! Fixtures shared by the topic files under `tests/`.
#![allow(clippy::unwrap_used)]
use secrecy::SecretString;
use serde_json::{Value, json};
use std::{
    net::{TcpListener, TcpStream},
    thread::{self, JoinHandle},
    time::Duration,
};
use tungstenite::{Message, WebSocket};

mod bridge;
mod pump;
mod session;
mod settings;
mod wire;

pub(super) const TOKEN: &str =
    "MTIzNDU2Nzg5MDEyMzQ1Njc4.GabcDE.abcdefghijklmnopqrstuvwxyz0123456789ABC";

pub(super) fn token() -> SecretString {
    SecretString::from(TOKEN)
}

pub(super) fn frame(op: u8, t: Option<&str>, d: Value) -> Message {
    Message::text(json!({ "op": op, "t": t, "s": 1, "d": d }).to_string())
}

pub(super) fn human(channel: &str, author: &str, text: &str) -> Message {
    frame(
        0,
        Some("MESSAGE_CREATE"),
        json!({ "channel_id": channel, "content": text, "author": { "id": author } }),
    )
}

/// A fake gateway on a local port: it runs `script` on the first connection.
pub(super) fn serve(
    script: impl FnOnce(WebSocket<TcpStream>) + Send + 'static,
) -> (u16, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        script(tungstenite::accept(stream).unwrap());
    });
    (port, handle)
}

pub(super) fn dial(port: u16) -> WebSocket<TcpStream> {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream)
        .unwrap()
        .0
}

/// The standard opening: hello, the bot's identify, ready.
pub(super) fn open(socket: &mut WebSocket<TcpStream>) -> Value {
    socket
        .send(frame(10, None, json!({ "heartbeat_interval": 1000 })))
        .unwrap();
    let Message::Text(identify) = socket.read().unwrap() else {
        panic!("identify expected");
    };
    socket.send(frame(0, Some("READY"), json!({}))).unwrap();
    serde_json::from_str(&identify).unwrap()
}
