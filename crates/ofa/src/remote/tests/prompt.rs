//! A terminal agent's question on the phone: the gate, the pane id, the
//! body, what reaches the app, and the refusals a stale or unfocused answer
//! gets. The backend stands in for the window and plans as it does.
use crate::agent_prompt::{self, Choose, Plan, Prompt};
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
const PATH: &str = "/api/agents/p3/prompt";
const APPROVAL: &str = "Bash command\n  cargo test\nDo you want to proceed?\n❯ 1. Yes\n  2. Yes, and don't ask again for cargo\n  3. Type something.\n";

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

/// The window as the route sees it: `p3` is focused and shows `screen`;
/// answers are planned against what it shows at that moment.
struct Window {
    screen: Mutex<String>,
    answered: Mutex<Vec<(String, Plan)>>,
}

impl Window {
    fn showing(screen: &str) -> Arc<Self> {
        Arc::new(Self {
            screen: Mutex::new(screen.to_owned()),
            answered: Mutex::new(Vec::new()),
        })
    }

    fn focused(pane_id: &str) -> Result<(), Failure> {
        if pane_id == "p3" {
            Ok(())
        } else {
            Err(Failure::Refused("focus it first".to_owned()))
        }
    }
}

impl Backend for Window {
    unused_calls!();
    fn prompt(&self, pane_id: &str) -> Result<Option<Prompt>, Failure> {
        Self::focused(pane_id)?;
        Ok(agent_prompt::read(&self.screen.lock().unwrap()))
    }
    fn choose(&self, pane_id: &str, choose: Choose) -> Result<Value, Failure> {
        Self::focused(pane_id)?;
        let shown = agent_prompt::read(&self.screen.lock().unwrap())
            .ok_or_else(|| Failure::Refused("already answered".to_owned()))?;
        let plan = agent_prompt::plan(&shown, choose)
            .map_err(|error| Failure::Refused(error.to_string()))?;
        self.answered
            .lock()
            .unwrap()
            .push((pane_id.to_owned(), plan));
        Ok(json!({ "queued": true }))
    }
}

/// A backend without the question methods, as the test doubles of other routes.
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

fn phone(backend: Arc<dyn Backend>, allow_terminal: bool) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let settings = Settings {
        allow_terminal,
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
    fn get(&self, path: &str) -> (u16, Value) {
        self.send(request(Method::Get, Some(&self.token), Vec::new(), path))
    }

    fn answer(&self, path: &str, body: &Value) -> (u16, Value) {
        self.send(request(
            Method::Post,
            Some(&self.token),
            body.to_string().into_bytes(),
            path,
        ))
    }

    fn send(&self, request: Request) -> (u16, Value) {
        let response = self.api.handle(&request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }
}

/// The question as the phone shows it, from a read of the route.
fn shown(phone: &Phone) -> Value {
    let (status, body) = phone.get(PATH);
    assert_eq!(status, 200);
    body["prompt"].clone()
}

fn pick(shown: &Value, number: u64) -> Value {
    let label = shown["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["number"] == number)
        .unwrap()["label"]
        .clone();
    json!({ "question": shown["question"], "number": number, "label": label })
}

#[test]
fn the_question_reads_with_its_choices_and_null_without_one() {
    let window = Window::showing(APPROVAL);
    let phone = phone(window.clone(), true);
    let prompt = shown(&phone);
    assert_eq!(
        prompt["question"],
        json!(["Bash command", "cargo test", "Do you want to proceed?"])
    );
    assert_eq!(prompt["selected"], 0);
    assert_eq!(
        prompt["choices"][1]["label"],
        "Yes, and don't ask again for cargo"
    );
    assert_eq!(prompt["choices"][2]["text"], true);
    *window.screen.lock().unwrap() = "Steps:\n1. Build\n2. Ship\n".to_owned();
    assert_eq!(phone.get(PATH), (200, json!({ "prompt": null })));
}

#[test]
fn a_choice_reaches_the_window_as_its_keys() {
    let window = Window::showing(APPROVAL);
    let phone = phone(window.clone(), true);
    let prompt = shown(&phone);
    assert_eq!(
        phone.answer(PATH, &pick(&prompt, 2)),
        (200, json!({ "queued": true }))
    );
    let answered = window.answered.lock().unwrap();
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].0, "p3");
    assert!(matches!(&answered[0].1, Plan::Keys(keys) if keys.len() == 2));
}

#[test]
fn a_question_that_changed_is_refused_with_409() {
    let window = Window::showing(APPROVAL);
    let phone = phone(window.clone(), true);
    let prompt = shown(&phone);
    *window.screen.lock().unwrap() = APPROVAL.replace("cargo test", "rm -rf build");
    let (status, body) = phone.answer(PATH, &pick(&prompt, 1));
    assert_eq!((status, &body["error"]), (409, &json!("refused")));
    assert!(window.answered.lock().unwrap().is_empty());
}

#[test]
fn a_words_choice_needs_its_words() {
    let window = Window::showing(APPROVAL);
    let phone = phone(window.clone(), true);
    let prompt = shown(&phone);
    assert_eq!(phone.answer(PATH, &pick(&prompt, 3)).0, 409);
    let mut with_words = pick(&prompt, 3);
    with_words["text"] = json!("run only the unit tests");
    assert_eq!(phone.answer(PATH, &with_words).0, 200);
    assert!(matches!(
        &window.answered.lock().unwrap()[0].1,
        Plan::Words { text, .. } if text == "run only the unit tests"
    ));
}

#[test]
fn an_unfocused_pane_is_refused() {
    let window = Window::showing(APPROVAL);
    let phone = phone(window.clone(), true);
    let prompt = shown(&phone);
    let other = "/api/agents/p9/prompt";
    assert_eq!(phone.get(other).0, 409);
    assert_eq!(phone.answer(other, &pick(&prompt, 1)).0, 409);
    assert!(window.answered.lock().unwrap().is_empty());
}

#[test]
fn the_terminal_gate_and_the_token_come_first() {
    let window = Window::showing(APPROVAL);
    let off = phone(window.clone(), false);
    assert_eq!(off.get(PATH).0, 403);
    let on = phone(window.clone(), true);
    let (status, _) = on.send(request(Method::Get, None, Vec::new(), PATH));
    assert_eq!(status, 401);
    let (status, _) = on.send(request(Method::Get, Some("wrong"), Vec::new(), PATH));
    assert_eq!(status, 401);
    assert!(window.answered.lock().unwrap().is_empty());
}

#[test]
fn a_bad_pane_id_or_body_is_refused_before_the_app() {
    let window = Window::showing(APPROVAL);
    let phone = phone(window.clone(), true);
    assert_eq!(phone.get("/api/agents/p%203/prompt").0, 400);
    let long = format!("/api/agents/{}/prompt", "p".repeat(200));
    assert_eq!(phone.get(&long).0, 400);
    for body in [
        json!({}),
        json!({ "question": "Bash command", "number": 1, "label": "Yes" }),
        json!({ "question": [], "number": "1", "label": "Yes" }),
        json!({ "question": [], "number": 1 }),
    ] {
        assert_eq!(phone.answer(PATH, &body).0, 400, "{body}");
    }
    let huge = json!({
        "question": [], "number": 1, "label": "Yes", "text": "x".repeat(MAX_BODY)
    });
    assert_eq!(phone.answer(PATH, &huge).0, 400);
    assert!(window.answered.lock().unwrap().is_empty());
}

#[test]
fn an_app_without_the_reader_says_it_did_not_answer() {
    let phone = phone(Arc::new(Plain), true);
    assert_eq!(phone.get(PATH).0, 504);
}
