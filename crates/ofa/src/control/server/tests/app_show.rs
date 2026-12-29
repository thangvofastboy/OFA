//! `app show` hands a launch at a display over to a headless OFA; any other
//! OFA refuses it, and only the display variables, bounded, are taken.
use crate::control::protocol::{Call, Caller, ErrorCode, Response, app::AppOp};
use crate::remote::{Login, LoginState};
use std::collections::BTreeMap;

fn show(vars: &[(&str, &str)], cx: &mut gpui::App) -> Response {
    let env: BTreeMap<String, String> = vars
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    crate::control::server::app::app(
        Call {
            caller: Caller::default(),
            op: AppOp::Show { env },
        },
        cx,
    )
}

fn code(response: &Response) -> Option<ErrorCode> {
    match response {
        Response::Error { code, .. } => Some(*code),
        _ => None,
    }
}

#[gpui::test]
fn an_app_not_started_headless_refuses_to_take_over(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        let answer = show(
            &[
                ("WAYLAND_DISPLAY", "wayland-0"),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ],
            cx,
        );
        assert_eq!(code(&answer), Some(ErrorCode::Unsupported), "{answer:?}");
    });
}

#[gpui::test]
fn only_bounded_display_variables_are_taken(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        let long = "x".repeat(crate::window_mode::MAX_VALUE + 1);
        for vars in [
            vec![("LD_PRELOAD", "/tmp/x.so")],
            vec![("DISPLAY", long.as_str())],
            vec![("DISPLAY", ":0\0")],
            vec![("XDG_RUNTIME_DIR", "relative")],
        ] {
            let answer = show(&vars, cx);
            assert_eq!(
                code(&answer),
                Some(ErrorCode::InvalidRequest),
                "{vars:?}: {answer:?}"
            );
        }
    });
}

#[gpui::test]
fn a_switch_under_way_answers_busy_and_quit_goes_headless(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        let login = Login::fixed(LoginState::LoggedIn);
        crate::window_mode::install(herdr_client::ConnectTarget::Local, login.clone(), cx);
        assert!(crate::window_mode::headless_capable(cx));
        login.set_switching(true);
        let answer = show(&[("DISPLAY", ":0")], cx);
        assert_eq!(code(&answer), Some(ErrorCode::Busy), "{answer:?}");
        login.set_switching(false);
        let quit = crate::control::server::app::app(
            Call {
                caller: Caller::default(),
                op: AppOp::Quit,
            },
            cx,
        );
        assert!(matches!(quit, Response::Done { .. }), "{quit:?}");
    });
}
