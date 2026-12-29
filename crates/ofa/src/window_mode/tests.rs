#![allow(clippy::unwrap_used)]
use super::probe::{self, Error, Target};
use super::{ENV_ALLOWED, MAX_VALUE, Session, SessionError};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    os::unix::net::UnixListener,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn a_session_takes_the_display_variables_and_nothing_else() {
    let session = Session::from_vars(&vars(&[
        ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus"),
        ("DISPLAY", ":0"),
        ("WAYLAND_DISPLAY", "wayland-0"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
    ]))
    .unwrap();
    assert_eq!(session.wayland.as_deref(), Some("wayland-0"));
    assert_eq!(
        session.runtime_dir.as_deref(),
        Some(Path::new("/run/user/1000"))
    );
    let names: Vec<_> = session.vars().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names.len(), ENV_ALLOWED.len());
    assert!(
        names
            .iter()
            .all(|name| ENV_ALLOWED.iter().any(|allowed| name == allowed))
    );
    // An empty value is unset.
    assert_eq!(
        Session::from_vars(&vars(&[("DISPLAY", "")])).unwrap(),
        Session::default()
    );
    assert!(matches!(
        Session::from_vars(&vars(&[("PATH", "/tmp")])),
        Err(SessionError::NotAllowed { .. })
    ));
    let long = "x".repeat(MAX_VALUE + 1);
    assert!(matches!(
        Session::from_vars(&vars(&[("DISPLAY", &long)])),
        Err(SessionError::TooLong { .. })
    ));
    assert!(matches!(
        Session::from_vars(&vars(&[("DISPLAY", ":0\0x")])),
        Err(SessionError::Nul { .. })
    ));
    assert!(matches!(
        Session::from_vars(&vars(&[("XDG_RUNTIME_DIR", "run/user")])),
        Err(SessionError::RelativeRuntimeDir)
    ));
}

#[test]
fn the_target_is_picked_as_gpui_picks_it() {
    let session = |pairs: &[(&str, &str)]| Session::from_vars(&vars(pairs)).unwrap();
    assert_eq!(
        Target::of(&session(&[
            ("WAYLAND_DISPLAY", "wayland-1"),
            ("XDG_RUNTIME_DIR", "/run/u"),
            ("DISPLAY", ":0")
        ]))
        .unwrap(),
        Target::Wayland(PathBuf::from("/run/u/wayland-1"))
    );
    assert_eq!(
        Target::of(&session(&[("WAYLAND_DISPLAY", "/tmp/w")])).unwrap(),
        Target::Wayland(PathBuf::from("/tmp/w"))
    );
    assert!(matches!(
        Target::of(&session(&[("WAYLAND_DISPLAY", "w")])),
        Err(Error::NoRuntimeDir)
    ));
    for (display, socket) in [(":0", "X0"), (":12.1", "X12"), ("unix:3", "X3")] {
        assert_eq!(
            Target::of(&session(&[("DISPLAY", display)])).unwrap(),
            Target::X11(Path::new("/tmp/.X11-unix").join(socket)),
            "{display}"
        );
    }
    for display in ["host:0", ":", ":a", "0"] {
        assert!(
            matches!(
                Target::of(&session(&[("DISPLAY", display)])),
                Err(Error::Unsupported { .. })
            ),
            "{display}"
        );
    }
    assert!(matches!(
        Target::of(&Session::default()),
        Err(Error::NoDisplay)
    ));
}

/// A Wayland session whose socket is `socket`.
fn wayland_at(socket: &Path) -> Session {
    Session {
        wayland: Some(socket.to_string_lossy().into_owned()),
        ..Session::default()
    }
}

fn message(object: u32, opcode: u32, arg: u32) -> Vec<u8> {
    [object, (12 << 16) | opcode, arg]
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect()
}

#[test]
fn a_wayland_display_that_answers_the_sync_passes() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("wayland-test");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut sync = [0u8; 12];
        stream.read_exact(&mut sync).unwrap();
        assert_eq!(sync.to_vec(), message(1, 0, 2));
        // `wl_display.delete_id` first, as a compositor may send it.
        stream.write_all(&message(1, 1, 2)).unwrap();
        stream.write_all(&message(2, 0, 7)).unwrap();
    });
    probe::probe(&wayland_at(&socket), Duration::from_secs(2)).unwrap();
    server.join().unwrap();
}

#[test]
fn a_display_that_accepts_and_never_answers_is_given_up_on() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("wayland-silent");
    let listener = UnixListener::bind(&socket).unwrap();
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let (_stream, _) = listener.accept().unwrap();
        // Holds the connection open, unanswered, until the test is done.
        let _ = wait.recv_timeout(Duration::from_secs(10));
    });
    let started = Instant::now();
    let answer = probe::probe(&wayland_at(&socket), Duration::from_millis(300));
    assert!(
        matches!(answer, Err(Error::NoAnswer { .. } | Error::Timeout { .. })),
        "{answer:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    drop(done);
    server.join().unwrap();
}

#[test]
fn a_missing_socket_or_a_wayland_error_fails() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope");
    assert!(matches!(
        probe::probe(&wayland_at(&missing), Duration::from_secs(1)),
        Err(Error::Connect { .. })
    ));
    let socket = dir.path().join("wayland-error");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut sync = [0u8; 12];
        stream.read_exact(&mut sync).unwrap();
        // `wl_display.error`, its arguments cut short: the probe stops at it.
        stream.write_all(&message(1, 0, 1)).unwrap();
    });
    assert!(matches!(
        probe::probe(&wayland_at(&socket), Duration::from_secs(2)),
        Err(Error::Garbled { .. })
    ));
    server.join().unwrap();
}

#[test]
fn only_this_users_own_runtime_folder_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    assert!(super::owned_by_me(dir.path()));
    assert!(!super::owned_by_me(&dir.path().join("missing")));
    // Root's, not this user's, unless the tests run as root.
    if rustix::process::getuid().as_raw() != 0 {
        assert!(!super::owned_by_me(Path::new("/")));
    }
}
