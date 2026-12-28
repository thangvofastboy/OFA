use crate::remote::http::{
    Handler, MAX_BODY, Method, ReadError, Reply, Request, Response, bind, read_request, serve,
    write_response, write_response_with,
};
use std::{
    io::{Cursor, Read, Write},
    net::TcpStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn read(bytes: &[u8]) -> Result<Request, ReadError> {
    read_request(
        &mut Cursor::new(bytes.to_vec()),
        Instant::now() + Duration::from_secs(5),
    )
}

#[test]
fn a_get_and_a_post_are_read_with_lowercased_headers_and_no_query() {
    let get = read(
        b"GET /api/queue?x=1 HTTP/1.1\r\nHost: 127.0.0.1:7878\r\nAuthorization: Bearer abc\r\n\r\n",
    )
    .unwrap();
    assert_eq!(get.method, Method::Get);
    assert_eq!(get.path, "/api/queue");
    assert_eq!(get.header("authorization"), Some("Bearer abc"));
    assert!(get.body.is_empty());
    let post =
        read(b"POST /api/stop HTTP/1.1\r\nHost: h\r\nContent-Length: 2\r\n\r\n{}extra").unwrap();
    assert_eq!(post.method, Method::Post);
    assert_eq!(post.body, b"{}", "pipelined bytes are not part of the body");
}

#[test]
fn malformed_requests_are_refused_without_guessing() {
    let cases: [(&[u8], ReadError); 12] = [
        (b"GET / HTTP/1.0\r\nHost: h\r\n\r\n", ReadError::Unsupported),
        (b"PUT / HTTP/1.1\r\nHost: h\r\n\r\n", ReadError::Unsupported),
        (b"BREW / HTTP/1.1\r\nHost: h\r\n\r\n", ReadError::Malformed),
        (b"GET HTTP/1.1\r\nHost: h\r\n\r\n", ReadError::Malformed),
        (b"GET x HTTP/1.1\r\nHost: h\r\n\r\n", ReadError::Malformed),
        (
            b"GET /a%2e HTTP/1.1\r\nHost: h\r\n\r\n",
            ReadError::Malformed,
        ),
        (
            b"GET / HTTP/1.1\r\nBad Header: x\r\n\r\n",
            ReadError::Malformed,
        ),
        (b"GET / HTTP/1.1\r\nNoColon\r\n\r\n", ReadError::Malformed),
        (
            b"POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\nx",
            ReadError::Malformed,
        ),
        (
            b"POST / HTTP/1.1\r\nContent-Length: -1\r\n\r\n",
            ReadError::Malformed,
        ),
        (
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
            ReadError::Unsupported,
        ),
        (
            b"POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nab",
            ReadError::Malformed,
        ),
    ];
    for (bytes, expected) in cases {
        assert_eq!(
            read(bytes).unwrap_err(),
            expected,
            "{}",
            String::from_utf8_lossy(bytes)
        );
    }
    assert_eq!(read(b"").unwrap_err(), ReadError::Closed);
}

#[test]
fn sizes_are_bounded() {
    let big_body = format!(
        "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY + 1
    );
    assert_eq!(read(big_body.as_bytes()).unwrap_err(), ReadError::TooLarge);
    let long_head = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(9000));
    assert_eq!(read(long_head.as_bytes()).unwrap_err(), ReadError::TooLarge);
    let many: String = (0..60).map(|i| format!("X{i}: y\r\n")).collect();
    let many = format!("GET / HTTP/1.1\r\n{many}\r\n");
    assert_eq!(read(many.as_bytes()).unwrap_err(), ReadError::TooLarge);
    let long_path = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(300));
    assert_eq!(
        read(long_path.as_bytes()).unwrap_err(),
        ReadError::Malformed
    );
}

/// A reader that never has anything: each read would block.
struct Stalled;

impl Read for Stalled {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        std::thread::sleep(Duration::from_millis(5));
        Err(std::io::ErrorKind::WouldBlock.into())
    }
}

#[test]
fn a_client_that_sends_nothing_times_out_at_the_deadline() {
    let started = Instant::now();
    let result = read_request(&mut Stalled, Instant::now() + Duration::from_millis(100));
    assert_eq!(result.unwrap_err(), ReadError::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_response_has_its_length_and_never_a_split_header() {
    let mut out = Vec::new();
    let response = Response {
        body: b"hi".to_vec(),
        headers: vec![("X-A", "fine".into()), ("X-B", "bad\r\nInjected: 1".into())],
        status: 404,
    };
    write_response(&mut out, &response).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.starts_with("HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nConnection: close\r\n")
    );
    assert!(text.contains("X-A: fine\r\n"));
    assert!(!text.contains("Injected"));
    assert!(text.ends_with("\r\n\r\nhi"));
}

#[test]
fn the_server_answers_over_a_real_socket_and_stops() {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let handler: Handler = Handler::new(|request| {
        Reply::Response(Response {
            body: request.path.clone().into_bytes(),
            headers: Vec::new(),
            status: 200,
        })
    });
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let thread = std::thread::spawn(move || {
        serve(
            &listener,
            crate::remote::http::Listener::Main,
            &Arc::default(),
            &handler,
            &serving,
        )
    });
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /hello HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 OK"));
    assert!(answer.ends_with("/hello"));
    // Garbage gets a status, not a hang.
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(b"\x00\x01garbage\r\n\r\n").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 400"));
    stop.store(true, Ordering::Release);
    thread.join().unwrap();
}

#[test]
fn a_kept_alive_response_says_so_and_a_closed_one_does_not() {
    let response = Response {
        body: b"ok".to_vec(),
        headers: Vec::new(),
        status: 200,
    };
    let mut kept = Vec::new();
    write_response_with(&mut kept, &response, true).unwrap();
    let text = String::from_utf8(kept).unwrap();
    assert!(text.contains("\r\nConnection: keep-alive\r\nKeep-Alive: timeout=30, max=100\r\n"));
    assert!(text.ends_with("\r\n\r\nok"));
    let mut closed = Vec::new();
    write_response_with(&mut closed, &response, false).unwrap();
    let text = String::from_utf8(closed).unwrap();
    assert!(text.contains("\r\nConnection: close\r\n"));
    assert!(!text.contains("Keep-Alive"));
}

#[test]
fn a_kept_alive_connection_serves_requests_in_turn_until_one_asks_to_close() {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let handler: Handler = Handler::new(|request| {
        Reply::Response(Response {
            body: request.path.clone().into_bytes(),
            headers: Vec::new(),
            status: 200,
        })
    });
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let thread = std::thread::spawn(move || {
        serve(
            &listener,
            crate::remote::http::Listener::Main,
            &Arc::default(),
            &handler,
            &serving,
        )
    });
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /one HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    // The first answer arrives while the connection stays open: read up to
    // its declared length, since the socket will not reach its end.
    let mut first = Vec::new();
    let mut chunk = [0; 1024];
    while !String::from_utf8_lossy(&first).ends_with("/one") {
        let read = stream.read(&mut chunk).unwrap();
        assert!(read > 0, "closed early");
        first.extend_from_slice(&chunk[..read]);
    }
    let first = String::from_utf8_lossy(&first).into_owned();
    assert!(first.contains("Connection: keep-alive"), "{first}");
    assert!(first.ends_with("/one"), "{first}");
    stream
        .write_all(b"GET /two HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut second = String::new();
    stream.read_to_string(&mut second).unwrap();
    assert!(second.contains("Connection: close"), "{second}");
    assert!(second.ends_with("/two"), "{second}");
    stop.store(true, Ordering::Release);
    thread.join().unwrap();
}

#[test]
fn only_the_picture_route_takes_a_large_body() {
    let big = vec![b'x'; MAX_BODY + 1];
    let head = |path: &str| {
        format!(
            "POST {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer t\r\nContent-Length: {}\r\n\r\n",
            big.len()
        )
        .into_bytes()
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut small = head("/api/decide");
    small.extend_from_slice(&big);
    assert_eq!(
        read_request(&mut small.as_slice(), deadline),
        Err(ReadError::TooLarge)
    );
    let mut picture = head("/api/terminal/image");
    picture.extend_from_slice(&big);
    assert_eq!(
        read_request(&mut picture.as_slice(), deadline)
            .unwrap()
            .body
            .len(),
        big.len()
    );
}

#[test]
fn insufficient_storage_has_its_reason() {
    let response = Response {
        body: Vec::new(),
        headers: Vec::new(),
        status: 507,
    };
    let mut written = Vec::new();
    write_response(&mut written, &response).unwrap();
    assert!(
        String::from_utf8(written)
            .unwrap()
            .starts_with("HTTP/1.1 507 Insufficient Storage\r\n")
    );
}

#[test]
fn a_clipboard_body_over_the_cap_is_refused() {
    let body = vec![b'x'; MAX_BODY + 1];
    let mut request = format!(
        "POST /api/clipboard HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    request.extend_from_slice(&body);
    assert_eq!(read(&request), Err(ReadError::TooLarge));
}

#[test]
fn a_pipelining_client_gets_its_first_answer_and_a_close() {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let handler: Handler = Handler::new(|request| {
        Reply::Response(Response {
            body: request.path.clone().into_bytes(),
            headers: Vec::new(),
            status: 200,
        })
    });
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let thread = std::thread::spawn(move || {
        serve(
            &listener,
            crate::remote::http::Listener::Main,
            &Arc::default(),
            &handler,
            &serving,
        )
    });
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /one HTTP/1.1\r\nHost: x\r\n\r\nGET /two HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    // Ends well before the 30 s idle timeout: the server closes at once.
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.contains("Connection: close"), "{answer}");
    assert!(answer.ends_with("/one"), "{answer}");
    stop.store(true, Ordering::Release);
    thread.join().unwrap();
}
