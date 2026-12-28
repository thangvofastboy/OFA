//! `ofa --headless`: the user's own app with no display, Linux only.

use super::*;

fn parse(args: &[&str]) -> Result<LaunchOptions, CliError> {
    LaunchOptions::parse(args.iter().copied())
}

#[cfg(target_os = "linux")]
#[test]
fn headless_parses_on_linux_with_the_local_target() {
    let options = parse(&["--headless"]).unwrap();
    assert_eq!(options.mode, LaunchMode::Headless);
    assert_eq!(options.target, ConnectTarget::Local);
}

#[cfg(target_os = "linux")]
#[test]
fn headless_combines_with_every_connection_option() {
    let socket = parse(&["--headless", "--socket", "/tmp/a-client.sock"]).unwrap();
    assert_eq!(socket.mode, LaunchMode::Headless);
    assert_eq!(
        socket.target,
        ConnectTarget::Socket("/tmp/a-client.sock".into())
    );
    let session = parse(&["--session", "work", "--dev", "--headless"]).unwrap();
    assert_eq!(session.mode, LaunchMode::Headless);
    assert_eq!(
        session.target,
        ConnectTarget::Session {
            name: "work".into(),
            development: true,
        }
    );
}

#[test]
fn headless_may_only_be_given_once() {
    assert_eq!(
        parse(&["--headless", "--headless"]).unwrap_err(),
        CliError::DuplicateOption("--headless")
    );
}

#[test]
fn help_still_wins_over_headless() {
    assert_eq!(
        parse(&["--headless", "--help"]).unwrap().mode,
        LaunchMode::Help
    );
}

#[test]
fn other_systems_refuse_headless_with_a_typed_error() {
    assert_eq!(
        headless_mode(false).unwrap_err(),
        CliError::UnsupportedHeadlessPlatform
    );
    assert_eq!(headless_mode(true).unwrap(), LaunchMode::Headless);
}

#[cfg(not(target_os = "linux"))]
#[test]
fn headless_is_refused_at_parse_off_linux() {
    assert_eq!(
        parse(&["--headless"]).unwrap_err(),
        CliError::UnsupportedHeadlessPlatform
    );
}

#[cfg(feature = "integration-test")]
#[test]
fn headless_conflicts_with_the_native_test_modes() {
    assert_eq!(
        parse(&["--headless", "--integration-test", "--socket", "/tmp/s"]).unwrap_err(),
        CliError::ConflictingTestModes
    );
    assert_eq!(
        parse(&["--sidebar-test", "--headless"]).unwrap_err(),
        CliError::ConflictingTestModes
    );
}

#[test]
fn headless_is_the_users_own_app_but_never_updates_or_asks() {
    assert!(LaunchMode::Headless.personal());
    assert!(LaunchMode::Normal.personal());
    assert!(!LaunchMode::Help.personal());
    assert!(!LaunchMode::BuildInfo.personal());
    // Updates and dialogs wait for a user at a display.
    assert!(LaunchMode::Normal.attended());
    assert!(!LaunchMode::Headless.attended());
    assert!(!LaunchMode::Help.attended());
}

#[cfg(feature = "integration-test")]
#[test]
fn native_test_modes_are_not_the_users_app() {
    for mode in [
        LaunchMode::Integration,
        LaunchMode::Sidebar,
        LaunchMode::Performance,
    ] {
        assert!(!mode.personal(), "{mode:?}");
        assert!(!mode.attended(), "{mode:?}");
    }
}
