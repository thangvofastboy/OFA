#![allow(clippy::unwrap_used)]

use super::*;
use std::io::Cursor;

#[test]
fn parses_actions_job_urls_and_rejects_others() {
    assert_eq!(
        parse_actions_job_url(
            "https://github.com/acme/widget/actions/runs/12345/job/67890?check_suite_focus=true"
        ),
        Some(("acme".into(), "widget".into(), 67890))
    );
    assert_eq!(
        parse_actions_job_url("http://github.com/acme/widget/actions/runs/123/job/456"),
        None
    );
    assert_eq!(
        parse_actions_job_url("https://evil.example/acme/widget/actions/runs/123/job/456"),
        None
    );
    assert_eq!(
        parse_actions_job_url("https://github.com/../secret/actions/runs/123/job/456"),
        None
    );
    assert_eq!(
        parse_actions_job_url("https://github.com/acme/widget/checks/123"),
        None
    );
}

#[test]
fn tail_keeps_end_and_refuses_oversize_stream() {
    let bytes = b"0123456789abcdef";
    let kept = tail(Cursor::new(bytes), 6, 32).unwrap();
    assert_eq!(kept, b"abcdef");

    let err = tail(Cursor::new(vec![b'x'; 40]), 8, 32).unwrap_err();
    assert!(matches!(err, Error::TooLong));
}

#[test]
fn excerpt_strips_noise_and_stops_on_last_error_line() {
    let raw = "\
\u{feff}2026-12-10T10:00:00.0000000Z \x1b[31mcompiling crate\x1b[0m\u{202e}
2026-12-10T10:00:01.0000000Z ##[error]Process completed with exit code 1.
2026-12-10T10:00:02.0000000Z Post job cleanup.
";
    let (cleaned, truncated) = excerpt(raw);
    assert_eq!(
        cleaned,
        "compiling crate\n##[error]Process completed with exit code 1."
    );
    assert!(truncated);

    let short = "2026-12-10T10:00:00.0000000Z ok\n";
    let (cleaned_short, truncated_short) = excerpt(short);
    assert_eq!(cleaned_short, "ok");
    assert!(!truncated_short);
}
