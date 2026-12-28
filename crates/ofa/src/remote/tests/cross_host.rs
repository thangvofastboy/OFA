//! Cross-device targeting via optional `host_id` on `/api/terminal/focus`,
//! `/api/terminal/input`, `/api/tabs/rename`, and `/api/agents/favorite`.
use crate::remote::{
    api::{Api, Backend, Failure},
    config::Settings,
    devices::Store,
    http::{Method, Request},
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

pub(super) type RecordedInput = (Input, Option<String>, Option<String>);

#[derive(Default)]
pub(super) struct CrossHostCalls {
    focuses: Mutex<Vec<(OwnedNavigationTarget, Option<String>)>>,
    pub(super) inputs: Mutex<Vec<RecordedInput>>,
    renames: Mutex<Vec<(String, String, Option<String>)>>,
    favorites: Mutex<Vec<(String, bool, Option<String>)>>,
}

impl Backend for CrossHostCalls {
    fn focus(&self, target: OwnedNavigationTarget) -> Result<Value, Failure> {
        self.focus_on(target, None)
    }

    fn focus_on(
        &self,
        target: OwnedNavigationTarget,
        host: Option<&str>,
    ) -> Result<Value, Failure> {
        self.focuses
            .lock()
            .unwrap()
            .push((target, host.map(str::to_owned)));
        Ok(json!({ "queued": true }))
    }

    fn type_in(&self, input: Input, pane: Option<String>) -> Result<Value, Failure> {
        self.type_all_on(vec![input], pane, None)
    }

    fn type_all_on(
        &self,
        inputs: Vec<Input>,
        pane: Option<String>,
        host: Option<&str>,
    ) -> Result<Value, Failure> {
        let mut typed = self.inputs.lock().unwrap();
        for input in inputs {
            typed.push((input, pane.clone(), host.map(str::to_owned)));
        }
        Ok(json!({ "queued": true }))
    }

    fn rename_tab_on(
        &self,
        tab_id: &str,
        name: &str,
        host: Option<&str>,
    ) -> Result<Value, Failure> {
        self.renames.lock().unwrap().push((
            tab_id.to_owned(),
            name.to_owned(),
            host.map(str::to_owned),
        ));
        Ok(json!({ "queued": true }))
    }

    fn favorite_on(
        &self,
        pane_id: &str,
        favorite: bool,
        host: Option<&str>,
    ) -> Result<bool, Failure> {
        self.favorites.lock().unwrap().push((
            pane_id.to_owned(),
            favorite,
            host.map(str::to_owned),
        ));
        Ok(true)
    }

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
}

pub(super) struct Phone {
    api: Api,
    pub(super) calls: Arc<CrossHostCalls>,
    now: Instant,
    token: String,
    _dir: tempfile::TempDir,
}

pub(super) fn phone() -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let calls = Arc::new(CrossHostCalls::default());
    let settings = Settings {
        allow_terminal: true,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        enabled: true,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), calls.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let paired = api.handle(
        &post(
            "/api/pair",
            None,
            &json!({ "code": code.digits, "name": "Phone" }),
        ),
        now,
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        calls,
        now,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

fn post(path: &str, token: Option<&str>, body: &Value) -> Request {
    let mut headers = vec![
        ("host".to_owned(), HOST.to_owned()),
        ("content-type".to_owned(), "application/json".to_owned()),
        ("x-ofa-remote".to_owned(), "1".to_owned()),
    ];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    Request {
        body: body.to_string().into_bytes(),
        headers,
        method: Method::Post,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Phone {
    pub(super) fn send(&self, path: &str, body: &Value) -> (u16, Value) {
        let response = self.api.handle(
            &post(path, Some(&self.token), body),
            self.now,
            1_700_000_000,
        );
        let answer = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, answer)
    }
}

#[test]
fn host_id_is_forwarded_to_focus_input_rename_and_favorite() {
    let phone = phone();

    assert_eq!(
        phone
            .send(
                "/api/terminal/focus",
                &json!({ "pane_id": "p_1", "host_id": "ssh:workstation" })
            )
            .0,
        200
    );
    assert_eq!(
        phone
            .send(
                "/api/terminal/input",
                &json!({ "text": "status", "pane_id": "p_1", "host_id": "ssh:workstation" })
            )
            .0,
        200
    );
    assert_eq!(
        phone
            .send(
                "/api/tabs/rename",
                &json!({ "tab_id": "t_1", "name": "Remote", "host_id": "ssh:workstation" })
            )
            .0,
        200
    );
    assert_eq!(
        phone
            .send(
                "/api/agents/favorite",
                &json!({ "pane_id": "p_1", "favorite": true, "host_id": "ssh:workstation" })
            )
            .0,
        200
    );

    assert_eq!(
        phone.calls.focuses.lock().unwrap().as_slice(),
        [(
            crate::navigation::NavigationTarget::Pane("p_1".to_owned()),
            Some("ssh:workstation".to_owned())
        )]
    );
    assert_eq!(
        phone.calls.inputs.lock().unwrap().as_slice(),
        [(
            Input::Text("status".to_owned()),
            Some("p_1".to_owned()),
            Some("ssh:workstation".to_owned())
        )]
    );
    assert_eq!(
        phone.calls.renames.lock().unwrap().as_slice(),
        [(
            "t_1".to_owned(),
            "Remote".to_owned(),
            Some("ssh:workstation".to_owned())
        )]
    );
    assert_eq!(
        phone.calls.favorites.lock().unwrap().as_slice(),
        [("p_1".to_owned(), true, Some("ssh:workstation".to_owned()))]
    );
}

#[test]
fn null_or_absent_host_id_defaults_to_none_and_invalid_host_id_is_rejected() {
    let phone = phone();

    assert_eq!(
        phone
            .send(
                "/api/terminal/focus",
                &json!({ "workspace_id": "w_1", "host_id": null })
            )
            .0,
        200
    );
    assert_eq!(phone.calls.focuses.lock().unwrap().last().unwrap().1, None);

    let too_long = "h".repeat(200);
    for (path, body) in [
        (
            "/api/terminal/focus",
            json!({ "pane_id": "p_1", "host_id": "" }),
        ),
        (
            "/api/terminal/input",
            json!({ "text": "hi", "host_id": 123 }),
        ),
        (
            "/api/tabs/rename",
            json!({ "tab_id": "t_1", "name": "Ok", "host_id": too_long }),
        ),
        (
            "/api/agents/favorite",
            json!({ "pane_id": "p_1", "favorite": true, "host_id": "" }),
        ),
    ] {
        let (status, answer) = phone.send(path, &body);
        assert_eq!(
            (status, answer["error"].as_str()),
            (400, Some("bad_request")),
            "{path}"
        );
    }
}
