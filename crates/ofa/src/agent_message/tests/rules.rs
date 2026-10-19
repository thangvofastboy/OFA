use super::*;

fn make(sender: Option<&str>, to: &str, text: &str) -> Result<AgentMessage, Error> {
    AgentMessage::new(&snapshot(1), sender, to, text)
}

#[test]
fn a_message_names_its_sender_and_is_one_line_with_enter() {
    let message = make(Some("p1"), "p0", "run\nthe   tests\u{7}").unwrap();
    assert_eq!(message.text, "run the tests");
    assert_eq!(message.to, "review");
    let [text, enter] = message.input();
    let ClientPaneInputEvent::TextCommit(typed) = text else {
        panic!("not text");
    };
    assert!(typed.ends_with("] run the tests"));
    assert!(typed.starts_with("[message from "));
    assert_eq!(enter, crate::menu::enter_key());
}

#[test]
fn a_caller_outside_any_agent_is_another_agent() {
    let message = make(None, "p0", "hi").unwrap();
    let [ClientPaneInputEvent::TextCommit(typed), _] = message.input() else {
        panic!("not text");
    };
    assert_eq!(typed, "[message from another agent] hi");
}

#[test]
fn refuses_empty_long_unknown_and_self_messages() {
    assert_eq!(make(None, "p0", " \n\u{7} ").unwrap_err(), Error::Empty);
    let long = "x".repeat(MAX_CHARS + 1);
    assert_eq!(
        make(None, "p0", &long).unwrap_err(),
        Error::TooLong { max: MAX_CHARS }
    );
    assert!(matches!(
        make(None, "nope", "hi").unwrap_err(),
        Error::NoAgent { .. }
    ));
    assert_eq!(make(Some("p0"), "p0", "hi").unwrap_err(), Error::ToSelf);
}

#[test]
fn a_new_boot_or_a_gone_pane_refuses_the_pending_message() {
    let message = make(None, "p0", "hi").unwrap();
    let mut snap = snapshot(1);
    assert_eq!(message.check(&snap), Ok(()));
    snap.boot_id = "another".into();
    assert!(message.check(&snap).is_err());
    snap.boot_id = "layout-test".into();
    snap.agents.clear();
    assert!(message.check(&snap).is_err());
}
