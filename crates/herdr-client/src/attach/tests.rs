use super::*;

fn shared() -> Shared {
    Shared {
        bytes: Vec::new(),
        ended: false,
        last_read: Instant::now(),
        size: (40, 20),
        start: 0,
    }
}

fn attach_over(state: Shared) -> Attach {
    Attach {
        shared: Arc::new(Mutex::new(state)),
        stop: Arc::new(AtomicBool::new(false)),
    }
}

#[test]
fn a_reader_gets_each_byte_once_and_a_full_frame_drops_what_came_before() {
    let attach = attach_over(shared());
    push(&mut lock(&attach.shared), false, b"ab").unwrap();
    let first = attach.read(0).unwrap();
    assert_eq!((first.bytes.as_slice(), first.next), (&b"ab"[..], 2));
    push(&mut lock(&attach.shared), false, b"c").unwrap();
    assert_eq!(attach.read(2).unwrap().bytes, b"c");
    // Acknowledged bytes are gone, so an old offset cannot be served again.
    assert_eq!(attach.read(0), None);
    assert_eq!(attach.read(9), None);

    push(&mut lock(&attach.shared), true, b"FULL").unwrap();
    let full = attach.read(3).unwrap();
    assert_eq!((full.bytes.as_slice(), full.next), (&b"FULL"[..], 7));
}

#[test]
fn output_nobody_reads_ends_the_attach_instead_of_growing() {
    let mut state = shared();
    push(&mut state, false, &vec![b'x'; MAX_PENDING]).unwrap();
    assert!(matches!(
        push(&mut state, false, b"y"),
        Err(crate::Error::Attach(Error::Behind))
    ));
    // A full repaint replaces the backlog rather than adding to it.
    push(&mut state, true, b"y").unwrap();
    assert_eq!(state.bytes, b"y");
}

#[cfg(unix)]
mod daemon {
    use super::*;
    use crate::protocol::{RenderEncoding, TerminalFrame, read_message};
    use crate::transport::Listener;

    fn send(stream: &mut Stream, message: ServerMessage) {
        write_message(stream, &message, MAX_FRAME_SIZE).unwrap();
    }

    fn receive(stream: &mut Stream) -> ClientMessage {
        read_message(stream, MAX_FRAME_SIZE).unwrap()
    }

    fn wait_for(attach: &Attach, from: u64) -> Chunk {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let chunk = attach.read(from).unwrap();
            if !chunk.bytes.is_empty() || Instant::now() > deadline {
                return chunk;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn ended_within(attach: &Attach) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !attach.ended() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        attach.ended()
    }

    fn daemon() -> (tempfile::TempDir, PathBuf, Listener) {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("c.sock");
        let listener = Listener::bind(&socket).unwrap();
        (dir, socket, listener)
    }

    fn accept(listener: &Listener) -> Stream {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
    }

    #[test]
    fn attaches_at_the_phone_size_streams_resizes_and_detaches_on_drop() {
        let (_dir, socket, listener) = daemon();
        let attach =
            Attach::start(socket, "term_1".into(), (42, 20), Duration::from_secs(30)).unwrap();
        let mut peer = accept(&listener);
        assert_eq!(
            receive(&mut peer),
            ClientMessage::TerminalHello {
                version: VERSION,
                cols: 42,
                rows: 20,
                cell_width_px: CELL.0,
                cell_height_px: CELL.1,
                pixel_mouse: false,
            }
        );
        send(
            &mut peer,
            ServerMessage::Welcome {
                version: VERSION,
                encoding: RenderEncoding::TerminalAnsi,
                error: None,
            },
        );
        assert_eq!(
            receive(&mut peer),
            ClientMessage::AttachTerminal {
                terminal_id: "term_1".into(),
                takeover: false,
            }
        );
        send(
            &mut peer,
            ServerMessage::Terminal(TerminalFrame {
                seq: 1,
                width: 42,
                height: 20,
                full: true,
                bytes: b"\x1b[2Jhi".to_vec(),
            }),
        );
        let chunk = wait_for(&attach, 0);
        assert_eq!(chunk.bytes, b"\x1b[2Jhi");

        attach.resize(60, 30);
        assert!(matches!(
            receive(&mut peer),
            ClientMessage::Resize {
                cols: 60,
                rows: 30,
                ..
            }
        ));
        drop(attach);
        assert_eq!(receive(&mut peer), ClientMessage::Detach);
    }

    #[test]
    fn a_refusal_or_an_idle_reader_ends_the_attach() {
        let (_dir, socket, listener) = daemon();
        let refused = Attach::start(
            socket.clone(),
            "term_1".into(),
            (42, 20),
            Duration::from_secs(30),
        )
        .unwrap();
        let mut peer = accept(&listener);
        let _hello = receive(&mut peer);
        send(
            &mut peer,
            ServerMessage::Welcome {
                version: VERSION,
                encoding: RenderEncoding::TerminalAnsi,
                error: Some("client version is newer".into()),
            },
        );
        assert!(ended_within(&refused));

        let idle =
            Attach::start(socket, "term_1".into(), (42, 20), Duration::from_millis(50)).unwrap();
        let mut peer = accept(&listener);
        let _hello = receive(&mut peer);
        send(
            &mut peer,
            ServerMessage::Welcome {
                version: VERSION,
                encoding: RenderEncoding::TerminalAnsi,
                error: None,
            },
        );
        let _attach = receive(&mut peer);
        // Nobody reads, so the worker detaches by itself.
        assert_eq!(receive(&mut peer), ClientMessage::Detach);
        assert!(ended_within(&idle));
    }
}
