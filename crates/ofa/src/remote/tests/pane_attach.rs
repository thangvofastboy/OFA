//! The phone's attach: grid parsing, the daemon's sockets, stripping the
//! daemon's string commands, and a fake daemon that the phone attaches to.
use crate::remote::pane_attach::{Size, api_socket, untrusted};
use std::path::Path;

#[test]
fn a_grid_is_cols_by_rows_within_bounds() {
    assert_eq!(Size::parse("42x20"), Some(Size { cols: 42, rows: 20 }));
    for bad in [
        "", "42", "x20", "42x", "4x20", "42x2", "999x20", "42x999", "-1x20", "42x20x1",
    ] {
        assert_eq!(Size::parse(bad), None, "{bad}");
    }
}

#[test]
fn the_api_socket_sits_beside_the_client_socket() {
    assert_eq!(
        api_socket(Path::new("/run/u/herdr-client.sock")).as_deref(),
        Some(Path::new("/run/u/herdr.sock"))
    );
    assert_eq!(api_socket(Path::new("/run/u/odd.sock")), None);
}

#[test]
fn string_commands_from_the_daemon_never_reach_the_phone() {
    let raw = b"a\x1b]0;title\x07b\x1b]52;c;aGk=\x1b\\c\x1b]8;;http://x\x1b\\d\x1bPq#0\x1b\\e\x1b_Ga=T\x1b\\f\x1b[31mg\x1b]cut";
    let (text, used) = untrusted(raw);
    assert_eq!(text, "abcdef\x1b[31mg");
    assert_eq!(
        used,
        raw.len() - b"\x1b]cut".len(),
        "the cut string is read again"
    );
}

#[test]
fn a_string_split_across_reads_is_held_back_and_removed_whole() {
    let raw = b"ab\x1b";
    let (text, used) = untrusted(raw);
    assert_eq!(
        (text.as_str(), used),
        ("ab", 2),
        "a lone ESC waits for its next byte"
    );
    let next = b"\x1b]52;c;aGk=\x07z";
    assert_eq!(untrusted(next), ("z".to_owned(), next.len()));
}

#[test]
fn eight_bit_string_introducers_are_removed_too() {
    // U+009D (OSC) and U+0090 (DCS), as UTF-8, ended by U+009C (ST) or BEL.
    let raw = "a\u{9d}52;c;aGk=\u{9c}b\u{90}q\x07c".as_bytes();
    assert_eq!(untrusted(raw), ("abc".to_owned(), raw.len()));
    let cut = "x\u{9d}52;c".as_bytes();
    assert_eq!(untrusted(cut), ("x".to_owned(), 1));
}

#[test]
fn an_endless_string_is_dropped_rather_than_held_forever() {
    let mut raw = b"a\x1b]".to_vec();
    raw.extend(std::iter::repeat_n(b'x', 70 * 1024));
    let (text, used) = untrusted(&raw);
    assert_eq!((text.as_str(), used), ("a", raw.len()));
}

#[cfg(unix)]
mod daemon {
    use super::*;
    use crate::remote::{
        pane_attach::{Attachable, Attaches},
        terminal::Colors,
    };
    use herdr_client::protocol::{
        ClientMessage, MAX_FRAME_SIZE, RenderEncoding, ServerMessage, TerminalFrame, read_message,
        write_message,
    };
    use serde_json::Value;
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::{UnixListener, UnixStream},
        thread,
        time::{Duration, Instant},
    };

    struct Daemon {
        _dir: tempfile::TempDir,
        api: UnixListener,
        client: UnixListener,
        socket: std::path::PathBuf,
    }

    fn daemon() -> Daemon {
        let dir = tempfile::tempdir().unwrap();
        let api = UnixListener::bind(dir.path().join("h.sock")).unwrap();
        let socket = dir.path().join("h-client.sock");
        let client = UnixListener::bind(&socket).unwrap();
        Daemon {
            _dir: dir,
            api,
            client,
            socket,
        }
    }

    fn focus(daemon: &Daemon, pane: &str) -> Attachable {
        Attachable {
            colors: Colors::default(),
            pane_id: pane.into(),
            socket: daemon.socket.clone(),
        }
    }

    /// Answers one `pane.get` for `pane` with terminal `term`.
    fn answer_pane(
        daemon: &Daemon,
        pane: &'static str,
        term: &'static str,
    ) -> thread::JoinHandle<Value> {
        let api = daemon.api.try_clone().unwrap();
        thread::spawn(move || {
            let (stream, _) = api.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let reply = serde_json::json!({ "id": "ofa:remote", "result": { "pane": { "pane_id": pane, "terminal_id": term } } });
            (&stream)
                .write_all(format!("{reply}\n").as_bytes())
                .unwrap();
            serde_json::from_str(&line).unwrap()
        })
    }

    /// Accepts the attach, greets it, and returns the stream and the hello.
    fn accept_attach(daemon: &Daemon) -> (UnixStream, ClientMessage, ClientMessage) {
        let (mut stream, _) = daemon.client.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let hello = read_message(&mut stream, MAX_FRAME_SIZE).unwrap();
        let welcome = ServerMessage::Welcome {
            version: 22,
            encoding: RenderEncoding::TerminalAnsi,
            error: None,
        };
        write_message(&mut stream, &welcome, MAX_FRAME_SIZE).unwrap();
        let attach = read_message(&mut stream, MAX_FRAME_SIZE).unwrap();
        (stream, hello, attach)
    }

    fn frame(stream: &mut UnixStream, bytes: &[u8]) {
        let frame = ServerMessage::Terminal(TerminalFrame {
            seq: 1,
            width: 42,
            height: 20,
            full: false,
            bytes: bytes.to_vec(),
        });
        write_message(stream, &frame, MAX_FRAME_SIZE).unwrap();
    }

    /// Serves until the answer carries output, as the phone's polling does.
    fn poll_data(streams: &Attaches, focus: &Attachable, size: Size, cursor: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let answer = streams.serve(focus.clone(), size, Some(cursor)).unwrap();
            if answer["data"] != "" || Instant::now() > deadline {
                return answer;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn the_phone_attaches_to_the_focused_pane_at_its_size_and_follows_focus() {
        let daemon = daemon();
        let streams = Attaches::default();
        let size = Size { cols: 42, rows: 20 };
        let asked = answer_pane(&daemon, "w1:p1", "term_a");
        let first = streams.serve(focus(&daemon, "w1:p1"), size, None).unwrap();
        assert_eq!(asked.join().unwrap()["params"]["pane_id"], "w1:p1");
        assert_eq!(
            (first["mode"].as_str(), first["reset"].as_bool()),
            (Some("stream"), Some(true))
        );
        assert_eq!(first["cursor"], "1:0");

        let (mut peer, hello, attach) = accept_attach(&daemon);
        assert!(matches!(
            hello,
            ClientMessage::TerminalHello {
                cols: 42,
                rows: 20,
                ..
            }
        ));
        assert_eq!(
            attach,
            ClientMessage::AttachTerminal {
                terminal_id: "term_a".into(),
                takeover: false
            }
        );
        frame(&mut peer, b"hi\x1b]0;t\x07!");
        let next = poll_data(&streams, &focus(&daemon, "w1:p1"), size, "1:0");
        assert_eq!(
            (next["data"].as_str(), next["reset"].as_bool()),
            (Some("hi!"), Some(false))
        );
        // The cursor counts the daemon's bytes, the stripped title included.
        assert_eq!(next["cursor"], "1:9");

        // Turning the phone asks the daemon for the new grid.
        let turned = Size { cols: 80, rows: 12 };
        streams
            .serve(focus(&daemon, "w1:p1"), turned, Some("1:9"))
            .unwrap();
        assert!(matches!(
            read_message::<_, ClientMessage>(&mut peer, MAX_FRAME_SIZE).unwrap(),
            ClientMessage::Resize {
                cols: 80,
                rows: 12,
                ..
            }
        ));

        // Another pane takes focus: the old attach lets go, a new one starts.
        let asked = answer_pane(&daemon, "w1:p2", "term_b");
        let moved = streams
            .serve(focus(&daemon, "w1:p2"), turned, Some("1:9"))
            .unwrap();
        asked.join().unwrap();
        assert_eq!(
            (moved["cursor"].as_str(), moved["reset"].as_bool()),
            (Some("2:0"), Some(true))
        );
        assert_eq!(
            read_message::<_, ClientMessage>(&mut peer, MAX_FRAME_SIZE).unwrap(),
            ClientMessage::Detach
        );
        let (_peer, _, attach) = accept_attach(&daemon);
        assert_eq!(
            attach,
            ClientMessage::AttachTerminal {
                terminal_id: "term_b".into(),
                takeover: false
            }
        );
    }

    #[test]
    fn a_pane_the_daemon_cannot_name_is_refused() {
        let daemon = daemon();
        let api = daemon.api.try_clone().unwrap();
        let answered = thread::spawn(move || {
            let (stream, _) = api.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            (&stream)
                .write_all(b"{\"id\":\"ofa:remote\",\"error\":{\"code\":\"pane_not_found\"}}\n")
                .unwrap();
        });
        let refused =
            Attaches::default().serve(focus(&daemon, "w9:p9"), Size { cols: 42, rows: 20 }, None);
        answered.join().unwrap();
        assert!(matches!(
            refused,
            Err(crate::remote::api::Failure::Refused(_))
        ));
    }
}

#[test]
fn an_esc_kept_before_a_removed_string_cannot_join_what_follows() {
    let doubled = b"\x1b\x1b]x\x07]52;c;aGk=\x07";
    assert!(!untrusted(doubled).0.contains('\x1b'));
    // Raw C2 C2 9D x BEL 9D …: removing `C2 9D x BEL` must not leave `C2 9D`.
    let eight_bit = b"\xc2\xc2\x9dx\x07\x9d52;c;aGk=\x07";
    assert!(!untrusted(eight_bit).0.contains('\u{9d}'));
    // Across reads: the first ESC is dropped, the held string read again.
    let first = b"a\x1b\x1b]junk";
    let (text, used) = untrusted(first);
    assert_eq!(text, "a");
    let mut rest = first[used..].to_vec();
    rest.extend_from_slice(b"\x07]8;;http://x\x07");
    assert!(!untrusted(&rest).0.contains('\x1b'));
}
