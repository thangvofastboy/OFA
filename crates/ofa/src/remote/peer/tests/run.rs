//! `remote peer run`: which paired computer a name means, and the words'
//! bounds, checked before anything is reached.
use super::*;
use crate::remote::peer::{Error, run};

#[test]
fn a_name_is_the_ssh_device_first_then_one_paired_name() {
    let mut desk = peer("desk.lan");
    desk.name = "Desk".to_owned();
    let mut twin = peer("twin.lan");
    twin.name = "Twin".to_owned();
    let mut other_twin = peer("twin2.lan");
    other_twin.name = "Twin".to_owned();
    let peers = vec![desk, twin, other_twin];
    assert_eq!(
        run::find(peers.clone(), "desk.lan").unwrap().host,
        "desk.lan"
    );
    assert_eq!(run::find(peers.clone(), "Desk").unwrap().host, "desk.lan");
    assert_eq!(
        run::find(peers.clone(), "twin.lan").unwrap().host,
        "twin.lan"
    );
    assert!(matches!(
        run::find(peers.clone(), "Twin"),
        Err(Error::Ambiguous { .. })
    ));
    assert!(matches!(run::find(peers, "nobody"), Err(Error::NotPaired)));
}

#[test]
fn the_words_are_bounded_before_anything_is_reached() {
    let words = |count: usize, each: usize| vec!["a".repeat(each); count];
    assert!(run::check(&words(1, 6)).is_ok());
    assert!(run::check(&words(run::MAX_WORDS, 1)).is_ok());
    assert!(run::check(&[]).is_err());
    assert!(run::check(&words(run::MAX_WORDS + 1, 1)).is_err());
    assert!(matches!(
        run::check(&words(2, run::MAX_BYTES)),
        Err(Error::PeerRunSize { .. })
    ));
}

#[test]
fn a_confirm_ask_is_read_bounded_and_without_controls() {
    use crate::remote::peer::link::Answered;
    use serde_json::json;
    let answered = |status: u16, body: serde_json::Value| Answered { body, status };
    let ask = |text: &str, ticket: &str| {
        answered(
            428,
            json!({ "error": "confirm_required", "ticket": ticket, "text": text }),
        )
    };
    let asked = run::asked(&ask("On desk: Quit\u{1b}[2J OFA", "ab12")).unwrap();
    assert_eq!(asked.ticket, "ab12");
    assert_eq!(asked.text, "On desk: Quit [2J OFA");
    let long = run::asked(&ask(&"x".repeat(2000), "ab12")).unwrap();
    assert_eq!(long.text.chars().count(), run::MAX_TEXT);
    assert!(run::asked(&ask("t", "")).is_none());
    assert!(run::asked(&ask("t", "../x")).is_none());
    assert!(run::asked(&ask("t", &"a".repeat(65))).is_none());
    assert!(
        run::asked(&answered(
            403,
            json!({ "error": "confirm_required", "ticket": "a", "text": "t" })
        ))
        .is_none()
    );
    assert!(
        run::asked(&answered(
            428,
            json!({ "error": "other", "ticket": "a", "text": "t" })
        ))
        .is_none()
    );
}
