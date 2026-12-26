use super::*;
use std::path::Path;

#[test]
fn the_api_socket_sits_beside_the_client_socket() {
    assert_eq!(
        api_socket(Path::new("/run/u/herdr-client.sock")).unwrap(),
        Path::new("/run/u/herdr.sock")
    );
}

#[test]
fn a_socket_with_another_name_has_no_api_socket() {
    for name in ["/run/u/odd.sock", "/run/u/herdr.sock", "/"] {
        let error = api_socket(Path::new(name)).unwrap_err();
        assert!(matches!(error, Error::NoSocket), "{name}");
        assert_eq!(error.reason(), Reason::Unsupported);
    }
}

#[cfg(unix)]
mod socket {
    use super::super::*;
    use crate::agent_peek::api::MAX_REPLY;
    use serde_json::{Value, json};
    use std::{
        error::Error as _,
        io::Write,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    fn ask(daemon: &Daemon, millis: u64) -> Result<Value> {
        call(
            &daemon.socket(),
            "pane.get",
            json!({ "pane_id": "w1:p1" }),
            within(millis),
        )
    }

    fn answered(reply: &'static str) -> Result<Value> {
        let daemon = Daemon::replying(reply);
        let result = ask(&daemon, 2000);
        daemon.asked();
        result
    }

    #[test]
    fn a_request_is_one_line_and_its_result_comes_back() {
        let daemon = Daemon::replying("{\"id\":\"x\",\"result\":{\"a\":1}}\ntrailing");
        assert_eq!(ask(&daemon, 2000).unwrap(), json!({ "a": 1 }));
        let asked = daemon.asked();
        assert_eq!(
            (&asked["method"], &asked["params"]),
            (&json!("pane.get"), &json!({ "pane_id": "w1:p1" }))
        );
    }

    #[test]
    fn a_silent_daemon_runs_out_of_time() {
        // It holds the connection open until the client has given up.
        let (release, released) = mpsc::channel::<()>();
        let daemon = Daemon::new(move |_| {
            let _ = released.recv_timeout(Duration::from_secs(5));
        });
        let error = ask(&daemon, 80).unwrap_err();
        release.send(()).unwrap();
        assert!(matches!(error, Error::Deadline), "{error:?}");
        assert_eq!(error.reason(), Reason::Unavailable);
        daemon.asked();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_daemon_that_stops_accepting_cannot_hold_a_connect() {
        use nix::sys::socket::{Backlog, listen};
        use std::os::unix::net::{UnixListener, UnixStream};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.sock");
        let listener = UnixListener::bind(&path).unwrap();
        listen(&listener, Backlog::new(0).unwrap()).unwrap();
        let _queued = UnixStream::connect(&path).unwrap();
        let (done, answer) = mpsc::channel();
        thread::spawn(move || done.send(call(&path, "pane.get", json!({}), within(80))));
        let error = answer
            .recv_timeout(Duration::from_secs(5))
            .expect("connect blocked past its deadline")
            .unwrap_err();
        assert!(matches!(error, Error::Deadline), "{error:?}");
    }

    #[test]
    fn trickled_bytes_do_not_restart_the_clock() {
        let daemon = Daemon::new(|stream| {
            for _ in 0..100 {
                if stream.write_all(b" ").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(30));
            }
        });
        let started = Instant::now();
        let error = ask(&daemon, 200).unwrap_err();
        assert!(matches!(error, Error::Deadline), "{error:?}");
        assert!(started.elapsed() < Duration::from_secs(2));
        daemon.asked();
    }

    #[test]
    fn a_passed_deadline_never_connects() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("h.sock");
        let error = call(&missing, "pane.get", json!({}), Instant::now()).unwrap_err();
        assert!(matches!(error, Error::Deadline), "{error:?}");
        let error = call(&missing, "pane.get", json!({}), within(500)).unwrap_err();
        assert!(matches!(error, Error::Io(_)), "{error:?}");
        assert!(error.source().is_some());
    }

    #[test]
    fn what_is_not_a_reply_is_not_decoded() {
        for reply in ["nonsense\n", "", "{\"result\":{", "\n"] {
            let error = answered(reply).unwrap_err();
            assert!(
                matches!(error, Error::Decode(Malformed::Json(_))),
                "{reply:?}: {error:?}"
            );
            assert!(error.source().is_some_and(|cause| cause.source().is_some()));
        }
        for reply in ["5\n", "[]\n", "null\n"] {
            assert!(matches!(
                answered(reply),
                Err(Error::Decode(Malformed::NotAnObject))
            ));
        }
    }

    #[test]
    fn a_reply_over_the_bound_is_refused_whole() {
        let daemon = Daemon::new(|stream| {
            let _ = stream.write_all(b"{\"result\":\"");
            let _ = stream.write_all(&vec![b'x'; MAX_REPLY]);
            let _ = stream.write_all(b"\"}\n");
        });
        let error = ask(&daemon, 5000).unwrap_err();
        assert!(
            matches!(error, Error::Decode(Malformed::Oversized)),
            "{error:?}"
        );
        daemon.asked();
    }

    #[test]
    fn a_daemon_error_keeps_its_code_and_gives_a_reason() {
        for (reply, code, reason) in [
            (
                "{\"error\":{\"code\":\"pane_not_found\",\"message\":\"gone\"}}\n",
                "pane_not_found",
                Reason::Gone,
            ),
            (
                "{\"error\":{\"code\":\"invalid_request\",\"message\":\"unknown variant\"}}\n",
                "invalid_request",
                Reason::Unsupported,
            ),
            (
                "{\"error\":{\"code\":\"bu\\u001bsy\"}}\n",
                "busy",
                Reason::Unavailable,
            ),
            (
                "{\"error\":{\"code\":-32600,\"message\":null}}\n",
                "-32600",
                Reason::Unavailable,
            ),
        ] {
            let error = answered(reply).unwrap_err();
            assert!(
                matches!(&error, Error::Daemon { code: got, .. } if got == code),
                "{error:?}"
            );
            assert_eq!(error.reason(), reason);
        }
    }
}
