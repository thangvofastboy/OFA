use super::*;
use crate::{
    company::{Companies, Company, DispatchTemplate, Routine},
    routines::{Schedule, Staged},
};

fn routine(name: &str, repo: Option<&str>) -> Routine {
    Routine {
        action: crate::company::RoutineAction::Dispatch,
        catch_up: crate::company::CatchUp::Skip,
        cron: Schedule::parse("0 2 * * *").unwrap(),
        enabled: true,
        name: name.into(),
        template: DispatchTemplate {
            repo: repo.map(str::to_owned),
            prompt: "Triage".into(),
            ..DispatchTemplate::default()
        },
    }
}

fn companies(cx: &mut App) {
    let main_root = REPO_KEY.trim_end_matches("/.git");
    let company = Company {
        name: "Shop".into(),
        slug: "shop".into(),
        routines: vec![
            routine("nightly", Some(main_root)),
            routine("elsewhere", Some("/nowhere/at/all")),
            Routine {
                action: crate::company::RoutineAction::Digest,
                ..routine("daily", None)
            },
        ],
        ..Company::default()
    };
    Companies::fixture(vec![company], Some("shop")).install(cx);
}

#[gpui::test]
fn routine_run_opens_the_repository_and_stages_the_dialog(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        companies(cx);
        view.update(cx, |view, cx| {
            connected(view);
            let caller = caller(Some("w4"));
            let open = |view: &mut HerdrWindow,
                        name: &str,
                        company,
                        window: &mut gpui::Window,
                        cx: &mut gpui::Context<HerdrWindow>| {
                super::super::routine::open(view, &caller, name, company, window, cx)
            };
            assert_eq!(
                error_code(&open(view, "nightly", None, window, cx)),
                Some(ErrorCode::Unsupported),
                "a custom socket's host runs no orchestrator"
            );
            view.endpoints[0].connection.target = herdr_client::ConnectTarget::Local;
            assert_eq!(
                error_code(&open(view, " ", None, window, cx)),
                Some(ErrorCode::InvalidRequest)
            );
            assert_eq!(
                error_code(&open(view, "nightly", Some("../etc"), window, cx)),
                Some(ErrorCode::InvalidRequest)
            );
            assert_eq!(
                error_code(&open(view, "ghost", None, window, cx)),
                Some(ErrorCode::NotFound)
            );
            assert_eq!(
                error_code(&open(view, "nightly", Some("lab"), window, cx)),
                Some(ErrorCode::NotFound)
            );
            assert_eq!(
                error_code(&open(view, "elsewhere", None, window, cx)),
                Some(ErrorCode::NotFound),
                "no workspace shows that repository"
            );
            let opened = open(view, "nightly", None, window, cx);
            assert!(matches!(opened, Response::Done { .. }), "{opened:?}");
        });
        // The main checkout's workspace, w3, waits for its routine.
        let target = herdr_client::ConnectTarget::Local;
        let staged = Staged::take(&target, "w3", cx).unwrap();
        assert_eq!(staged.routine.as_deref(), Some("nightly"));
        assert_eq!(staged.prompt, "Triage");
        assert!(Staged::take(&target, "w3", cx).is_none());
    });
}

#[gpui::test]
fn a_digest_routine_has_no_dispatch_dialog_to_open(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        companies(cx);
        view.update(cx, |view, cx| {
            connected(view);
            let response =
                super::super::routine::open(view, &caller(Some("w4")), "daily", None, window, cx);
            assert_eq!(error_code(&response), Some(ErrorCode::InvalidRequest));
            assert_eq!(view.menu.page, None);
        })
    });
}
