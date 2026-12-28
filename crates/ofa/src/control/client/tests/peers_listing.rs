//! `ofa remote peers`: read here from `peers.json`, never showing a token.
use super::*;
use crate::remote::peer::store::{self, PairedWith, Peer, Token};
use std::num::NonZeroU16;

const TOKEN: &str = "peer-token-0123456789abcdef";

fn peer(host: &str) -> Peer {
    Peer {
        device_id: format!("id-{host}"),
        host: host.to_owned(),
        name: format!("{host} computer"),
        paired: 1_700_000_000,
        paired_with: PairedWith::SshCode,
        peer_port: NonZeroU16::new(7879).unwrap(),
        server_key: "ab".repeat(32),
        token: Token::new(TOKEN.to_owned()),
    }
}

#[test]
fn peers_lists_name_host_and_date_but_never_the_token() {
    let dir = tempfile::tempdir().unwrap();
    store::save(dir.path(), &[peer("desk"), peer("lab")]).unwrap();
    let output = local::peers(Some(dir.path())).unwrap();
    assert!(
        output.text.contains("desk computer\tvia desk"),
        "{}",
        output.text
    );
    assert!(
        output.text.contains("lab computer\tvia lab"),
        "{}",
        output.text
    );
    let json = output.json.to_string();
    assert!(
        !output.text.contains(TOKEN) && !json.contains(TOKEN),
        "{json}"
    );
    assert!(!json.contains(&"ab".repeat(32)), "{json}");
    assert_eq!(
        output.json["peers"][0],
        serde_json::json!({
            "host": "desk",
            "name": "desk computer",
            "paired": 1_700_000_000,
            "paired_with": "ssh_code",
            "peer_port": 7879,
        })
    );
}

#[test]
fn no_file_or_no_state_dir_lists_none() {
    let dir = tempfile::tempdir().unwrap();
    for state in [Some(dir.path()), None] {
        let output = local::peers(state).unwrap();
        assert_eq!(output.json, serde_json::json!({ "peers": [] }));
        assert!(output.text.contains("No computers"), "{}", output.text);
    }
}

#[test]
fn an_unsafe_file_is_an_error_not_an_empty_list() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    store::save(dir.path(), &[peer("desk")]).unwrap();
    let path = store::path(dir.path());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let error = local::peers(Some(dir.path())).err().unwrap();
    assert!(
        error.to_string().contains("peers.json") || std::error::Error::source(&error).is_some(),
        "{error}"
    );
}

#[test]
fn remote_help_lists_peers() {
    let text = help::usage(Some("remote"));
    assert!(text.contains("ofa remote peers"), "{text}");
    assert!(text.contains("Never prints a token"), "{text}");
}
