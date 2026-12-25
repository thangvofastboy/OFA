use super::*;

fn status(state: &str, extra: &str) -> Vec<u8> {
    format!(r#"{{"BackendState":"{state}"{extra},"Peer":null}}"#).into_bytes()
}

fn read(stdout: &[u8], succeeded: bool) -> State {
    state_from(Answer {
        stdout,
        succeeded,
        truncated: false,
    })
}

#[test]
fn each_backend_state_maps_to_its_state() {
    assert_eq!(read(&status("Running", ""), true), State::Running);
    assert_eq!(read(&status("Stopped", ""), true), State::Off);
    assert_eq!(
        read(&status("NeedsMachineAuth", ""), true),
        State::AwaitingApproval
    );
    assert_eq!(read(&status("Starting", ""), true), State::Starting);
    assert_eq!(read(&status("NoState", ""), true), State::Unknown);
    assert_eq!(read(&status("SomethingNew", ""), true), State::Unknown);
    assert_eq!(read(br#"{"Peer":null}"#, true), State::Unknown);
}

#[test]
fn a_status_document_is_read_despite_a_failed_exit() {
    assert_eq!(read(&status("Stopped", ""), false), State::Off);
    assert_eq!(
        read(&status("NeedsLogin", ""), false),
        State::SignedOut { sign_in: None }
    );
}

#[test]
fn a_peer_this_client_does_not_expect_does_not_hide_the_state() {
    let odd = br#"{"BackendState":"Running","Peer":{"k":{"TailscaleIPs":null,"Online":"yes"}}}"#;
    assert_eq!(read(odd, true), State::Running);
}

#[test]
fn signed_out_keeps_only_a_tailscale_sign_in_page() {
    let signed_out = |url: &str| {
        read(
            &status("NeedsLogin", &format!(r#","AuthURL":"{url}""#)),
            true,
        )
    };
    assert_eq!(
        signed_out("https://login.tailscale.com/a/abc123"),
        State::SignedOut {
            sign_in: Some("https://login.tailscale.com/a/abc123".into())
        }
    );
    assert_eq!(signed_out(""), State::SignedOut { sign_in: None });
}

#[test]
fn a_sign_in_page_elsewhere_is_refused() {
    for raw in [
        "http://login.tailscale.com/a/abc",
        "https://login.tailscale.com.evil.example/a/abc",
        "https://x@login.tailscale.com/a/abc",
        "https://x:y@login.tailscale.com/a/abc",
        "https://login.tailscale.com:8443/a/abc",
        "https://evil.example/?login.tailscale.com",
        "javascript:alert(1)",
        "not a url",
    ] {
        assert_eq!(sign_in_page(raw), None, "{raw}");
    }
    let long = format!(
        "https://login.tailscale.com/a/{}",
        "x".repeat(MAX_SIGN_IN_URL)
    );
    assert_eq!(sign_in_page(&long), None);
}

#[test]
fn a_failure_without_a_status_document_means_not_running() {
    let message = b"failed to connect to local tailscaled; it doesn't appear to be running";
    assert_eq!(read(message, false), State::NotRunning);
    assert_eq!(read(b"", false), State::NotRunning);
}

#[test]
fn unreadable_or_cut_output_is_unknown_not_a_wrong_fix() {
    assert_eq!(read(b"not json", true), State::Unknown);
    let cut = state_from(Answer {
        stdout: &status("Running", ""),
        succeeded: true,
        truncated: true,
    });
    assert_eq!(cut, State::Unknown);
}
