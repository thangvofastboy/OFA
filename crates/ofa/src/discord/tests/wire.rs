use super::*;
use crate::discord::{
    Error,
    rest::{chunks, valid_id},
    token::valid,
    wire::{self, Frame, Inbound},
};
use std::time::Duration;

fn parse(text: &str) -> (Result<Frame, Error>, Option<u64>) {
    let mut seq = None;
    (wire::parse(text, &mut seq), seq)
}

#[test]
fn a_person_message_becomes_inbound() {
    let Message::Text(text) = human("111111111111111111", "222222222222222222", "run the tests")
    else {
        unreachable!()
    };
    let (frame, seq) = parse(&text);
    assert_eq!(
        frame.unwrap(),
        Frame::Message(Inbound {
            channel: "111111111111111111".into(),
            author: "222222222222222222".into(),
            text: "run the tests".into(),
        })
    );
    assert_eq!(seq, Some(1));
}

#[test]
fn a_bot_message_is_never_an_order() {
    let text = r#"{"op":0,"t":"MESSAGE_CREATE","s":3,"d":{"channel_id":"1","content":"hi","author":{"id":"2","bot":true}}}"#;
    assert_eq!(parse(text).0.unwrap(), Frame::Other);
}

#[test]
fn hello_interval_is_bounded() {
    let hello = |millis: u64| format!(r#"{{"op":10,"d":{{"heartbeat_interval":{millis}}}}}"#);
    assert_eq!(
        parse(&hello(1)).0.unwrap(),
        Frame::Hello {
            interval: Duration::from_secs(1)
        }
    );
    assert_eq!(
        parse(&hello(41_250)).0.unwrap(),
        Frame::Hello {
            interval: Duration::from_millis(41_250)
        }
    );
    assert!(matches!(
        parse(r#"{"op":10,"d":{}}"#).0,
        Err(Error::Protocol)
    ));
}

#[test]
fn control_frames_and_garbage() {
    assert_eq!(parse(r#"{"op":11}"#).0.unwrap(), Frame::HeartbeatAck);
    assert_eq!(parse(r#"{"op":7}"#).0.unwrap(), Frame::Reconnect);
    assert_eq!(
        parse(r#"{"op":9,"d":false}"#).0.unwrap(),
        Frame::InvalidSession
    );
    assert!(matches!(parse("not json").0, Err(Error::Protocol)));
    assert!(matches!(
        parse(r#"{"op":0,"t":"MESSAGE_CREATE","d":{"content":1}}"#).0,
        Err(Error::Protocol)
    ));
}

#[test]
fn long_content_is_cut() {
    let long = "x".repeat(5_000);
    let text = format!(
        r#"{{"op":0,"t":"MESSAGE_CREATE","d":{{"channel_id":"1","content":"{long}","author":{{"id":"2"}}}}}}"#
    );
    let Frame::Message(message) = parse(&text).0.unwrap() else {
        panic!("message expected");
    };
    assert_eq!(message.text.chars().count(), 2_000);
}

#[test]
fn identify_carries_the_token_and_intents() {
    let sent: Value = serde_json::from_str(&wire::identify(&token())).unwrap();
    assert_eq!(sent["op"], 2);
    assert_eq!(sent["d"]["token"], TOKEN);
    assert_eq!(sent["d"]["intents"], (1 << 9) | (1 << 15));
    let beat: Value = serde_json::from_str(&wire::heartbeat(Some(7))).unwrap();
    assert_eq!(
        (beat["op"].clone(), beat["d"].clone()),
        (json!(1), json!(7))
    );
    assert!(serde_json::from_str::<Value>(&wire::heartbeat(None)).unwrap()["d"].is_null());
}

#[test]
fn token_and_channel_shapes() {
    assert!(valid(TOKEN));
    assert!(!valid("short.a.b"));
    assert!(!valid(&TOKEN.replace('.', "")));
    assert!(!valid(&format!("{TOKEN} x")));
    assert!(valid_id("123456789012345678"));
    assert!(!valid_id("../../users/@me"));
    assert!(!valid_id("12345"));
}

#[test]
fn messages_are_split_to_discords_limit() {
    let parts = chunks(&"é".repeat(4_500));
    assert_eq!(
        parts
            .iter()
            .map(|part| part.chars().count())
            .collect::<Vec<_>>(),
        [2_000, 2_000, 500]
    );
    assert!(chunks("  \n ").is_empty());
}
