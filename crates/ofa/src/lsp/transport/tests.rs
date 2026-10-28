#![allow(clippy::unwrap_used)]
use super::*;
use serde_json::json;
use std::io::Cursor;

#[test]
fn messages_round_trip_one_after_another() {
    let mut bytes = Vec::new();
    write(&mut bytes, &json!({"id": 1, "method": "a"})).unwrap();
    write(&mut bytes, &json!({"id": 2, "text": "xin chào"})).unwrap();
    let mut reader = Cursor::new(bytes);
    assert_eq!(read(&mut reader).unwrap().unwrap()["method"], "a");
    assert_eq!(read(&mut reader).unwrap().unwrap()["text"], "xin chào");
    assert!(
        read(&mut reader).unwrap().is_none(),
        "closed between messages"
    );
}

#[test]
fn other_headers_are_skipped_and_case_does_not_matter() {
    let body = br#"{"ok":true}"#;
    let text = format!(
        "content-type: application/vscode-jsonrpc\r\ncontent-length: {}\r\n\r\n",
        body.len()
    );
    let mut bytes = text.into_bytes();
    bytes.extend_from_slice(body);
    assert_eq!(read(&mut Cursor::new(bytes)).unwrap().unwrap()["ok"], true);
}

#[test]
fn bad_or_oversized_messages_end_the_connection() {
    let read_text = |text: &str| read(&mut Cursor::new(text.as_bytes().to_vec()));
    assert!(matches!(
        read_text("Content-Length: x\r\n\r\n"),
        Err(Error::Header)
    ));
    assert!(matches!(read_text("\r\n{}"), Err(Error::Header)));
    let huge = format!("Content-Length: {}\r\n\r\n", MAX_MESSAGE + 1);
    assert!(matches!(read_text(&huge), Err(Error::TooLarge { .. })));
    assert!(matches!(
        read_text("Content-Length: 5\r\n\r\n{}"),
        Err(Error::Io(_))
    ));
    assert!(matches!(
        read_text("Content-Length: 2\r\n\r\nno"),
        Err(Error::Json(_))
    ));
    let endless = "x".repeat(MAX_HEADER * 2);
    assert!(matches!(read_text(&endless), Err(Error::Header)));
}
