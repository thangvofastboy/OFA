use super::*;
use std::path::PathBuf;

#[test]
fn a_utf8_daemon_socket_is_sent_as_it_is() {
    assert_eq!(
        daemon_string(PathBuf::from("/run/herdr/herdr-client.sock")).unwrap(),
        "/run/herdr/herdr-client.sock"
    );
}

#[cfg(unix)]
#[test]
fn a_daemon_socket_that_is_not_utf8_is_a_typed_error_not_a_missing_daemon() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let raw = OsString::from_vec(b"/run/\xff/herdr-client.sock".to_vec());
    let error = daemon_string(PathBuf::from(&raw)).unwrap_err();
    assert!(matches!(
        &error,
        crate::Error::ControlDaemonSocketEncoding { path } if path.as_os_str() == raw
    ));
    assert_eq!(status(&error), exit::REFUSED);
}
