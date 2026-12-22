//! A phone's new task: limits as wide as the desktop dialog's, `[tasks]`
//! defaults the form can always send back, and the session pinned as the
//! dialog pins it.
use super::tasks::{Phone, start_body};
use crate::remote::{http::Method, tasks};
use herdr_client::ConnectTarget;
use serde_json::json;
use std::ffi::OsString;

fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |name| {
        vars.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| OsString::from(value))
    }
}

#[test]
fn the_forms_defaults_pass_the_phones_bounds_whatever_tasks_says() {
    let config = crate::config::Tasks {
        max_running: Some(20),
        max_total: Some(1000),
        max_depth: Some(100),
        ..crate::config::Tasks::default()
    };
    let defaults = tasks::defaults(&config);
    assert_eq!(defaults["limits"]["max_running"], json!(20));
    assert_eq!(
        defaults["limits"]["max_total"],
        json!(crate::tasks::LIMIT_MAX_TOTAL)
    );
    assert_eq!(
        defaults["limits"]["max_depth"],
        json!(crate::tasks::LIMIT_MAX_STEP)
    );

    let phone = Phone::on();
    let mut body = start_body();
    body["limits"] = defaults["limits"].clone();
    let (status, answer) = phone.send(Method::Post, "/api/tasks", Some(&body.to_string()));
    assert_eq!(status, 200, "{answer}");
}

#[test]
fn the_phone_allows_what_the_desktop_dialog_allows() {
    let phone = Phone::on();
    for (key, max) in [
        ("max_running", crate::tasks::LIMIT_MAX_STEP),
        ("max_total", crate::tasks::LIMIT_MAX_TOTAL),
        ("max_depth", crate::tasks::LIMIT_MAX_STEP),
    ] {
        let mut body = start_body();
        body["limits"][key] = json!(max);
        let (status, answer) = phone.send(Method::Post, "/api/tasks", Some(&body.to_string()));
        assert_eq!(status, 200, "{key}: {answer}");
    }
}

/// The phone's root is recorded on the app's `HERDR_SESSION`, which
/// `ofa task spawn` identifies its supervisor's pane by, not on `Local`.
#[test]
fn a_phones_root_is_pinned_to_the_apps_session() {
    assert_eq!(
        tasks::start_target(&ConnectTarget::Local, env(&[("HERDR_SESSION", "work")])).unwrap(),
        ConnectTarget::Session {
            name: "work".into(),
            development: false,
        }
    );
    assert_eq!(
        tasks::start_target(&ConnectTarget::Local, env(&[])).unwrap(),
        ConnectTarget::Local
    );
    for name in ["HERDR_SOCKET_PATH", "HERDR_CLIENT_SOCKET_PATH"] {
        let refused =
            tasks::start_target(&ConnectTarget::Local, env(&[(name, "/tmp/s")])).unwrap_err();
        assert!(
            matches!(
                refused,
                tasks::Error::Engine(crate::tasks::Error::UnsupportedTarget)
            ),
            "{refused:?}"
        );
        assert_eq!(tasks::response(refused).status, 409, "{name}");
    }
}
