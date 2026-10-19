use super::*;
use crate::config_sync::{Entry, Remote, fetch, push};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    thread,
};

/// Answers one request with `status` and `body`, handing back the request.
fn server(status: &str, body: &str) -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (sender, receiver) = mpsc::channel();
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut seen = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let read = stream.read(&mut chunk).unwrap();
            seen.extend_from_slice(&chunk[..read]);
            let text = String::from_utf8_lossy(&seen).into_owned();
            if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                let length = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if rest.len() >= length {
                    break;
                }
            }
            if read == 0 {
                break;
            }
        }
        stream.write_all(reply.as_bytes()).unwrap();
        sender
            .send(String::from_utf8_lossy(&seen).into_owned())
            .unwrap();
    });
    (address, receiver)
}

#[test]
fn only_https_or_a_local_address_with_a_header_safe_key_is_taken() {
    assert!(Remote::new("https://abc.supabase.co", "key").is_ok());
    assert!(Remote::new("http://localhost:54321", "key").is_ok());
    assert!(Remote::new("http://127.0.0.1:54321", "key").is_ok());
    for bad in [
        "http://abc.supabase.co",
        "ftp://x",
        "nonsense",
        "https://u:p@x.co",
        "https://x.co?a=b",
    ] {
        assert!(
            matches!(Remote::new(bad, "key"), Err(Error::Address)),
            "{bad}"
        );
    }
    assert!(matches!(Remote::new("https://x.co", ""), Err(Error::Token)));
    assert!(matches!(
        Remote::new("https://x.co", "bad key"),
        Err(Error::Token)
    ));
    assert_eq!(
        Remote::new("https://abc.supabase.co", "k").unwrap().host(),
        "abc.supabase.co"
    );
}

#[test]
fn fetch_reads_the_rows_and_sends_the_key_as_supabase_asks() {
    let (address, request) = server("200 OK", r#"[{"slug":"a","content":"name = \"A\"\n"}]"#);
    let found = fetch(&Remote::new(&address, "secret-key").unwrap()).unwrap();
    assert_eq!(
        found,
        [Entry {
            slug: "a".into(),
            content: "name = \"A\"\n".into()
        }]
    );
    let text = request.recv().unwrap().to_ascii_lowercase();
    assert!(text.starts_with("get /rest/v1/ofa_company_files?select=slug%2ccontent"));
    assert!(text.contains("apikey: secret-key"));
    assert!(text.contains("authorization: bearer secret-key"));
}

#[test]
fn push_upserts_by_slug_without_the_key_in_the_body() {
    let (address, request) = server("201 Created", "");
    let entries = [Entry {
        slug: "a".into(),
        content: "name = \"A\"\n".into(),
    }];
    push(&Remote::new(&address, "secret-key").unwrap(), &entries).unwrap();
    let text = request.recv().unwrap();
    assert!(text.starts_with("POST /rest/v1/ofa_company_files?on_conflict=slug"));
    assert!(
        text.to_ascii_lowercase()
            .contains("resolution=merge-duplicates")
    );
    let body = text.split_once("\r\n\r\n").unwrap().1;
    assert!(body.contains(r#""slug":"a""#));
    assert!(!body.contains("secret-key"));
}

#[test]
fn refusals_are_typed() {
    for (status, check) in [
        ("401 Unauthorized", 0),
        ("404 Not Found", 1),
        ("500 Internal Server Error", 2),
    ] {
        let (address, _) = server(status, "{}");
        let error = fetch(&Remote::new(&address, "k").unwrap()).unwrap_err();
        match check {
            0 => assert!(matches!(error, Error::Authentication)),
            1 => assert!(matches!(error, Error::NoTable)),
            _ => assert!(matches!(error, Error::Status(500))),
        }
    }
}

#[test]
fn too_many_or_too_large_answers_are_refused() {
    let rows: Vec<String> = (0..=MAX_FILES)
        .map(|n| format!(r#"{{"slug":"s{n}","content":""}}"#))
        .collect();
    let (address, _) = server("200 OK", &format!("[{}]", rows.join(",")));
    assert!(matches!(
        fetch(&Remote::new(&address, "k").unwrap()),
        Err(Error::TooMuch)
    ));
}
