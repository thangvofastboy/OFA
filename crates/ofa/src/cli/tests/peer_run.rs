//! `remote peer run NAME -- WORDS`: the words after `--` pass on whole, with
//! their own flags and help, and nothing else may follow the name.
use super::*;
use control::{ControlCommand, RemoteCommand};

fn invocation(args: &[&str]) -> control::Invocation {
    match LaunchOptions::parse(args.iter().copied()).unwrap().mode {
        LaunchMode::Control(invocation) => *invocation,
        mode => panic!("{args:?} parsed as {mode:?}"),
    }
}

fn peer_run(peer: &str, words: &[&str]) -> ControlCommand {
    ControlCommand::Remote(RemoteCommand::PeerRun {
        peer: peer.to_owned(),
        words: words.iter().map(|word| (*word).to_owned()).collect(),
    })
}

#[test]
fn the_words_after_the_separator_keep_their_flags() {
    let parsed = invocation(&[
        "remote", "peer", "run", "desk", "--json", "--", "tab", "list", "--json", "--window", "2",
        "--help",
    ]);
    assert!(parsed.json);
    assert_eq!(parsed.window, None);
    assert_eq!(
        parsed.command,
        peer_run(
            "desk",
            &["tab", "list", "--json", "--window", "2", "--help"]
        )
    );
    assert_eq!(
        invocation(&["remote", "peer", "run", "desk", "--", "status"]).command,
        peer_run("desk", &["status"])
    );
}

#[test]
fn a_peer_run_needs_a_name_a_separator_and_words() {
    for args in [
        &["remote", "peer"][..],
        &["remote", "peer", "list"],
        &["remote", "peer", "run"],
        &["remote", "peer", "run", "desk"],
        &["remote", "peer", "run", "desk", "status"],
        &["remote", "peer", "run", "desk", "--"],
        &["remote", "peer", "run", "--", "status"],
    ] {
        assert!(
            LaunchOptions::parse(args.iter().copied()).is_err(),
            "{args:?}"
        );
    }
    // A bare separator anywhere else is still refused.
    assert!(LaunchOptions::parse(["status", "--"]).is_err());
}

#[test]
fn help_before_the_separator_is_the_family_help() {
    assert_eq!(
        invocation(&["remote", "peer", "run", "desk", "--help", "--", "status"]).command,
        ControlCommand::Help(Some("remote"))
    );
}
