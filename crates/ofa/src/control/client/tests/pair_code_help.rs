use super::*;
use crate::control::protocol::settings::{PairCode, Reply};

#[test]
fn remote_help_says_the_code_is_for_a_shell_reached_over_ssh() {
    let text = help::usage(Some("remote"));
    assert!(text.contains("ofa remote pair-code"), "{text}");
    assert!(text.contains("SSH"), "{text}");
}

#[test]
fn pair_code_prints_the_code_and_its_json_shape() {
    let output = local::pair_code(&PairCode {
        digits: "482916".into(),
        expires_in: 120,
    })
    .unwrap();
    assert!(output.text.contains("482916"), "{}", output.text);
    assert!(output.text.contains("120 seconds"), "{}", output.text);
    assert_eq!(
        output.json,
        serde_json::json!({ "code": "482916", "expires_in": 120 })
    );
}

#[test]
fn the_ssh_client_is_read_from_ssh_connection_as_an_address_or_not_at_all() {
    use std::ffi::OsStr;
    let reported = local::reported_client(Some(OsStr::new("192.0.2.7 51022 10.0.0.2 22")));
    assert_eq!(reported, "192.0.2.7".parse().ok());
    let v6 = local::reported_client(Some(OsStr::new("2001:db8::7 51022 2001:db8::1 22")));
    assert_eq!(v6, "2001:db8::7".parse().ok());
    for junk in ["", "not-an-address 1 2 3", "$(reboot) 1 2 3"] {
        assert_eq!(
            local::reported_client(Some(OsStr::new(junk))),
            None,
            "{junk}"
        );
    }
    assert_eq!(local::reported_client(None), None);
}

#[test]
fn remote_status_asks_the_running_app_for_the_peer_listener_only_when_it_runs() {
    use crate::remote::PeerListener;
    let reply = Response::Settings {
        reply: Reply::RemoteState {
            peer: PeerListener::Off,
        },
    };
    assert_eq!(local::peer_listener_of(Ok(reply)), Some(PeerListener::Off));
    assert_eq!(
        local::peer_listener_of(Err(crate::Error::ControlNoResponse)),
        None
    );
}
