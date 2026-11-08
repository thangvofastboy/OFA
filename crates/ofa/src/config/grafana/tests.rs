#![allow(clippy::unwrap_used)]
use super::*;

fn url(text: &str) -> Grafana {
    Grafana { url: text.into() }
}

#[test]
fn empty_turns_the_tab_off_and_is_fine() {
    assert!(url("").validate().is_ok());
}

#[test]
fn https_is_taken_and_localhost_may_be_plain_http() {
    for ok in [
        "https://grafana.example.com",
        "https://grafana.example.com/",
        "http://localhost:3000",
        "http://127.0.0.1:3000",
    ] {
        assert!(url(ok).validate().is_ok(), "{ok}");
    }
}

#[test]
fn plain_http_to_another_host_is_refused() {
    assert!(matches!(
        url("http://grafana.example.com").validate(),
        Err(Error::Insecure)
    ));
    // The send path parses without validating, so it refuses too.
    assert!(matches!(
        parse("http://grafana.example.com"),
        Err(Error::Insecure)
    ));
    assert!(parse("http://[::1]:3000").is_ok());
}

#[test]
fn credentials_queries_and_odd_schemes_are_refused() {
    for bad in [
        "https://user:pass@grafana.example.com",
        "https://grafana.example.com?x=1",
        "https://grafana.example.com/#frag",
        "ftp://grafana.example.com",
        "grafana.example.com",
        "file:///etc/passwd",
    ] {
        assert!(url(bad).validate().is_err(), "{bad}");
    }
    let long = format!("https://{}.example.com", "a".repeat(MAX_URL));
    assert!(url(&long).validate().is_err());
}
