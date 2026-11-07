use super::super::http::{endpoint, get};
use secrecy::SecretString;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};
use url::Url;

#[test]
fn the_endpoint_keeps_the_base_path_and_origin() {
    let base = Url::parse("https://grafana.example.com/grafana/").unwrap();
    let url = endpoint(&base, "/api/search", &[("query", "a b")]).unwrap();
    assert_eq!(url.origin(), base.origin());
    assert_eq!(url.path(), "/grafana/api/search");
    assert_eq!(url.query(), Some("query=a+b"));
}

/// A server that answers every request with a redirect to another host: the
/// token must not follow it, and the call must fail with the 3xx.
#[test]
fn a_redirect_is_an_error_and_is_not_followed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = [0u8; 2048];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(
                b"HTTP/1.1 302 Found\r\nLocation: http://203.0.113.9/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    let base = Url::parse(&format!("http://127.0.0.1:{port}")).unwrap();
    let url = endpoint(&base, "/api/health", &[]).unwrap();
    let token = SecretString::from("glsa_0123456789abcdef".to_owned());
    let result = get(&url, &token);
    assert!(
        matches!(result, Err(super::super::Error::Status(302))),
        "{result:?}"
    );
}

/// Against a real Grafana, opt-in: `OFA_GRAFANA_TEST_URL` and
/// `OFA_GRAFANA_TEST_TOKEN` must both be set, else it does nothing.
#[test]
#[ignore = "needs OFA_GRAFANA_TEST_URL and OFA_GRAFANA_TEST_TOKEN"]
fn a_real_grafana_answers_the_alert_list_and_the_search() {
    let (Ok(url), Ok(token)) = (
        std::env::var("OFA_GRAFANA_TEST_URL"),
        std::env::var("OFA_GRAFANA_TEST_TOKEN"),
    ) else {
        return;
    };
    let base = Url::parse(&url).unwrap();
    let token = SecretString::from(token);
    let alerts = crate::grafana::alerts(&base, &token).unwrap();
    assert!(alerts.iter().all(|alert| !alert.name.is_empty()));
    let found = crate::grafana::search(&base, &token, "check").unwrap();
    assert!(found.iter().all(|dash| dash.url.starts_with("/d/")));
}
