//! A phone's line as one request: `{"inputs": [...]}` is checked whole before
//! any of it is typed, and any input or tap makes the live feed sample faster.
use super::{
    cross_host::phone,
    terminal::{fixture, open, request},
};
use crate::agent_notes::SUBMIT_DELAY;
use crate::remote::{
    http::Method,
    terminal::{BatchRefusal, Input, MAX_BATCH_TEXT, MAX_INPUTS, messages, parse_inputs},
};
use herdr_client::protocol::ClientKeyCode;
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

const TAILNET: IpAddr = IpAddr::V4(Ipv4Addr::new(100, 66, 48, 9));
const INPUT: &str = "/api/terminal/input";

fn enter() -> Input {
    Input::Key {
        code: ClientKeyCode::Enter,
        control: false,
    }
}

#[test]
fn a_batch_keeps_its_order() {
    let body = json!({ "inputs": [{ "text": "ls" }, { "key": "tab" }, { "key": "enter" }] });
    assert_eq!(
        parse_inputs(&body),
        Ok(vec![
            Input::Text("ls".to_owned()),
            Input::Key {
                code: ClientKeyCode::Tab,
                control: false,
            },
            enter(),
        ])
    );
}

#[test]
fn a_malformed_or_oversized_batch_is_refused_whole() {
    let too_many: Vec<Value> = (0..=MAX_INPUTS)
        .map(|_| json!({ "key": "enter" }))
        .collect();
    let piece = "x".repeat(256);
    let too_long: Vec<Value> = (0..=MAX_BATCH_TEXT / 256)
        .map(|_| json!({ "text": piece }))
        .collect();
    for (body, refusal) in [
        (json!({ "inputs": [] }), BatchRefusal::Shape),
        (json!({ "inputs": "ls" }), BatchRefusal::Shape),
        (json!({ "inputs": too_many }), BatchRefusal::Shape),
        (json!({ "inputs": too_long }), BatchRefusal::TooLong),
        (
            json!({ "inputs": [{ "key": "enter" }], "text": "ls" }),
            BatchRefusal::Mixed,
        ),
        (
            json!({ "inputs": [{ "text": "ls" }, { "key": "rm" }] }),
            BatchRefusal::Input {
                index: 1,
                reason: "That key cannot be sent from a phone",
            },
        ),
        (
            json!({ "inputs": [{ "text": "ls" }, 7] }),
            BatchRefusal::Input {
                index: 1,
                reason: "That key cannot be sent from a phone",
            },
        ),
    ] {
        assert_eq!(parse_inputs(&body), Err(refusal), "{body}");
    }
}

#[test]
fn the_largest_allowed_batch_passes() {
    let keys: Vec<Value> = (0..MAX_INPUTS).map(|_| json!({ "key": "enter" })).collect();
    assert_eq!(
        parse_inputs(&json!({ "inputs": keys })).map(|v| v.len()),
        Ok(MAX_INPUTS)
    );
    let piece = "x".repeat(256);
    let text: Vec<Value> = (0..MAX_BATCH_TEXT / 256)
        .map(|_| json!({ "text": piece }))
        .collect();
    assert!(parse_inputs(&json!({ "inputs": text })).is_ok());
}

#[test]
fn one_request_types_the_whole_line_in_order() {
    let f = fixture(open(TAILNET));
    let token = f.pair();
    let body = json!({ "inputs": [{ "text": "ls" }, { "key": "enter" }] });
    let (status, _) = f.send(&request(Method::Post, INPUT, Some(&token), Some(&body)));
    assert_eq!(status, 200);
    // Two pane messages: the words, then Enter on its own.
    assert_eq!(
        *f.echo.messages.lock().unwrap(),
        vec![vec![Input::Text("ls".to_owned())], vec![enter()]]
    );
}

#[test]
fn a_batch_reaches_the_named_pane_on_the_named_host() {
    let phone = phone();
    let body = json!({
        "inputs": [{ "text": "ls" }, { "key": "enter" }],
        "pane_id": "p_1",
        "host_id": "ssh:workstation",
    });
    assert_eq!(phone.send(INPUT, &body).0, 200);
    let at = |input| {
        (
            input,
            Some("p_1".to_owned()),
            Some("ssh:workstation".to_owned()),
        )
    };
    assert_eq!(
        *phone.calls.inputs.lock().unwrap(),
        vec![at(Input::Text("ls".to_owned())), at(enter())]
    );
}

#[test]
fn a_batch_with_one_bad_input_types_nothing() {
    let f = fixture(open(TAILNET));
    let token = f.pair();
    let body = json!({ "inputs": [{ "text": "ls" }, { "key": "rm" }] });
    let (status, answer) = f.send(&request(Method::Post, INPUT, Some(&token), Some(&body)));
    // Not `bad_request`: a phone falls back to one input per request only on that.
    assert_eq!((status, &answer["error"]), (400, &json!("bad_inputs")));
    assert!(f.echo.typed.lock().unwrap().is_empty());
}

#[test]
fn a_batch_still_passes_the_terminal_gate() {
    let f = fixture(crate::remote::config::Settings::default());
    let token = f.pair();
    let body = json!({ "inputs": [{ "text": "ls" }] });
    let (status, _) = f.send(&request(Method::Post, INPUT, Some(&token), Some(&body)));
    assert_eq!(status, 403);
    assert!(f.echo.typed.lock().unwrap().is_empty());
}

#[test]
fn typing_or_tapping_makes_the_feed_sample_faster() {
    let typed = fixture(open(TAILNET));
    let token = typed.pair();
    assert_eq!(typed.api.last_input(), None);
    let one = json!({ "text": "ls" });
    let refused = json!({ "key": "rm" });
    typed.send(&request(Method::Post, INPUT, Some(&token), Some(&refused)));
    assert_eq!(typed.api.last_input(), None);
    typed.send(&request(Method::Post, INPUT, Some(&token), Some(&one)));
    assert_eq!(typed.api.last_input(), Some(typed.now));

    let tapped = fixture(open(TAILNET));
    let token = tapped.pair();
    let tap = json!({ "row": 3, "offset": 2, "text": "$ ls", "revision": "1:1" });
    tapped.send(&request(
        Method::Post,
        "/api/terminal/click",
        Some(&token),
        Some(&tap),
    ));
    assert_eq!(tapped.api.last_input(), Some(tapped.now));
}

#[test]
fn each_enter_is_a_message_of_its_own() {
    let text = |t: &str| Input::Text(t.to_owned());
    let tab = Input::Key {
        code: ClientKeyCode::Tab,
        control: false,
    };
    let now = Duration::ZERO;
    // Enter waits for the agent to take the words before it, never after a key alone.
    assert_eq!(
        messages(vec![
            text("a"),
            tab.clone(),
            text("b"),
            enter(),
            text("c"),
            enter(),
            enter(),
            tab.clone(),
            enter(),
        ]),
        vec![
            (now, vec![text("a"), tab.clone(), text("b")]),
            (SUBMIT_DELAY, vec![enter()]),
            (now, vec![text("c")]),
            (SUBMIT_DELAY, vec![enter()]),
            (now, vec![enter()]),
            (now, vec![tab]),
            (now, vec![enter()]),
        ]
    );
    assert_eq!(messages(vec![enter()]), vec![(now, vec![enter()])]);
    assert!(messages(Vec::new()).is_empty());
}

#[test]
fn a_failure_after_part_was_typed_is_never_a_refusal() {
    let f = fixture(open(TAILNET));
    let token = f.pair();
    let body = json!({ "inputs": [{ "text": "ls" }, { "key": "enter" }] });
    // The Enter's message fails after the words reached the pane.
    *f.echo.refuse_at.lock().unwrap() = Some(1);
    let (status, answer) = f.send(&request(Method::Post, INPUT, Some(&token), Some(&body)));
    assert_eq!((status, &answer["error"]), (500, &json!("partly_typed")));
    assert_eq!(
        *f.echo.typed.lock().unwrap(),
        vec![Input::Text("ls".to_owned())]
    );

    // Nothing typed: the refusal is passed on as it is.
    let f = fixture(open(TAILNET));
    let token = f.pair();
    *f.echo.refuse_at.lock().unwrap() = Some(0);
    let (status, _) = f.send(&request(Method::Post, INPUT, Some(&token), Some(&body)));
    assert_eq!(status, 409);
    assert!(f.echo.typed.lock().unwrap().is_empty());
}
