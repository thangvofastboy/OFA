//! Starring an agent from the phone: the token, the method, the body's
//! limits, what reaches the app, and an unknown pane.
use crate::remote::{
    api::{Api, Backend, Failure},
    config::Settings,
    devices::Store,
    http::{MAX_BODY, Method, Request},
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";
const PATH: &str = "/api/agents/favorite";

/// The methods every backend must answer, which these tests never reach.
macro_rules! unused_calls {
    () => {
        fn agents(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn decide(&self, _: &[i64], _: bool) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn overview(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn queue(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn stop(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn screen(&self, _: Option<&str>, _: bool) -> Result<Option<Screen>, Failure> {
            Ok(None)
        }
        fn type_in(&self, _: Input, _: Option<String>) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn focus(&self, _: OwnedNavigationTarget) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn run(&self, _: Command) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn scroll(&self, _: i16) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn click(&self, _: u16, _: u32, _: &str, _: &str, _: bool) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn refresh_usage(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn ports(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn send_image(&self, _: crate::remote::api::Image) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
            Ok(json!({}))
        }
    };
}

/// Records the stars the route hands the app; only `p3` runs an agent.
#[derive(Default)]
struct Stars {
    calls: Mutex<Vec<(String, bool)>>,
}

impl Backend for Stars {
    unused_calls!();
    fn favorite(&self, pane_id: &str, favorite: bool) -> Result<bool, Failure> {
        self.calls
            .lock()
            .unwrap()
            .push((pane_id.to_owned(), favorite));
        Ok(pane_id == "p3")
    }
}

/// A backend that does not star, as the test doubles of other routes.
struct Plain;

impl Backend for Plain {
    unused_calls!();
}

struct Phone {
    api: Api,
    now: Instant,
    token: String,
    _dir: tempfile::TempDir,
}

fn phone(backend: Arc<dyn Backend>) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let settings = Settings {
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        enabled: true,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), backend);
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let paired = api.handle(
        &request(
            Method::Post,
            None,
            json!({ "code": code.digits, "name": "Phone" })
                .to_string()
                .into_bytes(),
            "/api/pair",
        ),
        now,
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        now,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

fn request(method: Method, token: Option<&str>, body: Vec<u8>, path: &str) -> Request {
    let mut headers = vec![("host".to_owned(), HOST.to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    if method == Method::Post {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        headers.push(("x-ofa-remote".to_owned(), "1".to_owned()));
    }
    Request {
        body,
        headers,
        method,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Phone {
    fn star(&self, body: &Value) -> (u16, Value) {
        self.send(request(
            Method::Post,
            Some(&self.token),
            body.to_string().into_bytes(),
            PATH,
        ))
    }

    fn send(&self, request: Request) -> (u16, Value) {
        let response = self.api.handle(&request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }
}

#[test]
fn a_star_reaches_the_app_and_answers_an_empty_object() {
    let stars = Arc::new(Stars::default());
    let phone = phone(stars.clone());
    assert_eq!(
        phone.star(&json!({ "pane_id": "p3", "favorite": true })),
        (200, json!({}))
    );
    assert_eq!(
        phone.star(&json!({ "pane_id": "p3", "favorite": false })),
        (200, json!({}))
    );
    assert_eq!(
        *stars.calls.lock().unwrap(),
        [("p3".to_owned(), true), ("p3".to_owned(), false)]
    );
}

#[test]
fn a_pane_without_an_agent_is_not_found() {
    let phone_with_stars = phone(Arc::new(Stars::default()));
    let (status, body) = phone_with_stars.star(&json!({ "pane_id": "p9", "favorite": true }));
    assert_eq!((status, &body["error"]), (404, &json!("no_agent")));
    // A backend that keeps no favorites finds no agent either.
    let plain = phone(Arc::new(Plain));
    assert_eq!(
        plain.star(&json!({ "pane_id": "p3", "favorite": true })).0,
        404
    );
}

#[test]
fn only_a_paired_phone_may_post_a_star() {
    let stars = Arc::new(Stars::default());
    let phone = phone(stars.clone());
    let body = json!({ "pane_id": "p3", "favorite": true })
        .to_string()
        .into_bytes();
    let (status, _) = phone.send(request(Method::Post, None, body.clone(), PATH));
    assert_eq!(status, 401);
    let (status, _) = phone.send(request(Method::Post, Some("wrong"), body, PATH));
    assert_eq!(status, 401);
    let (status, _) = phone.send(request(Method::Get, Some(&phone.token), Vec::new(), PATH));
    assert_eq!(status, 405);
    assert!(stars.calls.lock().unwrap().is_empty());
}

#[test]
fn a_body_out_of_bounds_is_refused_before_the_app() {
    let stars = Arc::new(Stars::default());
    let phone = phone(stars.clone());
    for body in [
        json!({ "favorite": true }),
        json!({ "pane_id": "", "favorite": true }),
        json!({ "pane_id": "p".repeat(4096), "favorite": true }),
        json!({ "pane_id": "p3" }),
        json!({ "pane_id": "p3", "favorite": "yes" }),
        json!({ "pane_id": 3, "favorite": true }),
    ] {
        assert_eq!(phone.star(&body).0, 400, "{body}");
    }
    let huge = format!(
        r#"{{"pane_id":"p3","favorite":true,"pad":"{}"}}"#,
        "x".repeat(MAX_BODY)
    );
    let (status, _) = phone.send(request(
        Method::Post,
        Some(&phone.token),
        huge.into_bytes(),
        PATH,
    ));
    assert_eq!(status, 400);
    assert!(stars.calls.lock().unwrap().is_empty());
}
