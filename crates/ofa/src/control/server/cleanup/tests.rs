#![allow(clippy::unwrap_used)]
use super::*;
use crate::{
    cleanup::{Docker, FailureKind, RemovalStage, Report, Unavailable},
    control::protocol::ErrorCode,
    sidebar::layout_tests::fixture_window,
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod auto;
mod host;
mod junk;
mod open_failed;

/// The layout fixture, as the local daemon's own session when `local`.
fn window(local: bool, cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.local_daemon_peer = local;
        view
    })
}

fn shown(hidden: bool) -> Shown {
    Shown { hidden, host: None }
}

fn caller() -> Caller {
    Caller::default()
}

fn code(response: &Response) -> Option<ErrorCode> {
    match response {
        Response::Error { code, .. } => Some(*code),
        _ => None,
    }
}

fn open_in(view: &Entity<HerdrWindow>, caller: &Caller, cx: &mut VisualTestContext) -> Response {
    cx.update(|window, cx| view.update(cx, |view, cx| open(view, caller, window, cx)))
}

fn read_in(
    view: &Entity<HerdrWindow>,
    caller: &Caller,
    cx: &mut VisualTestContext,
) -> Result<State, Response> {
    view.read_with(cx, |view, _| read(view, caller))
}

fn nothing_found() -> Report {
    Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

fn opened(already_open: bool) -> Response {
    Response::Cleanup {
        reply: Reply::Opened { already_open },
    }
}

/// Puts a drawer in each state and says whether its work was cancelled.
type Seed = fn(&mut HerdrWindow) -> Option<Arc<AtomicBool>>;

fn seeds() -> [(&'static str, Seed); 4] {
    [
        ("scanning", |view| Some(view.seed_cleanup_scanning())),
        ("removing", |view| {
            Some(view.seed_cleanup_removing(&nothing_found()))
        }),
        ("report", |view| {
            view.seed_cleanup_report(&nothing_found(), &[]);
            None
        }),
        ("failed", |view| {
            view.seed_cleanup_failed();
            None
        }),
    ]
}

#[gpui::test]
fn a_window_that_is_not_this_machines_session_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = window(false, cx);
    let refused = open_in(&view, &caller(), cx);
    assert_eq!(code(&refused), Some(ErrorCode::Failed));
    // Nothing opened, so nothing scanned another machine's paths.
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));
    assert_eq!(
        code(&read_in(&view, &caller(), cx).unwrap_err()),
        Some(ErrorCode::Failed)
    );
}

#[gpui::test]
fn a_caller_of_another_session_never_reaches_this_windows_drawer(cx: &mut TestAppContext) {
    let (view, cx) = window(true, cx);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.seed_cleanup_report(&nothing_found(), &[])
        })
    });
    let elsewhere = Caller {
        daemon_socket: Some("/tmp/another-session.sock".into()),
        ..caller()
    };
    assert_eq!(
        code(&open_in(&view, &elsewhere, cx)),
        Some(ErrorCode::WorkspaceNotFound)
    );
    assert_eq!(
        code(&read_in(&view, &elsewhere, cx).unwrap_err()),
        Some(ErrorCode::WorkspaceNotFound)
    );
    // Its own daemon's window serves.
    let own = view.read_with(cx, |view, _| {
        view.endpoints[0]
            .connection
            .target
            .socket_path()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    });
    let own = Caller {
        daemon_socket: Some(own),
        ..caller()
    };
    assert!(matches!(read_in(&view, &own, cx), Ok(State::Report { .. })));
}

#[gpui::test]
fn reading_a_window_without_a_drawer_opens_nothing(cx: &mut TestAppContext) {
    let (view, cx) = window(true, cx);
    assert_eq!(read_in(&view, &caller(), cx).unwrap(), State::Closed);
    assert!(view.read_with(cx, |view, _| view.cleanup_drawer.is_none()));
}

#[gpui::test]
fn status_reads_the_drawer_in_every_state(cx: &mut TestAppContext) {
    let (view, cx) = window(true, cx);
    let read = |seed: Seed, cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.update(cx, |view, _| seed(view)));
        read_in(&view, &caller(), cx).unwrap()
    };
    let [(_, scanning), (_, removing), (_, report), (_, failed)] = seeds();
    assert_eq!(read(scanning, cx), State::Scanning { step: None });
    assert_eq!(
        read(removing, cx),
        State::Removing {
            command: None,
            current: None,
            done: 0,
            stage: RemovalStage::Items,
            total: 0
        }
    );
    let State::Report {
        report,
        last_removal,
    } = read(report, cx)
    else {
        panic!("no report");
    };
    assert!(report.nothing_to_clean && last_removal.is_none());
    assert_eq!(
        read(failed, cx),
        State::Failed {
            message: None,
            reason: FailureKind::Busy
        }
    );
}

#[gpui::test]
fn open_leaves_a_drawer_alone_in_every_state_even_while_it_removes(cx: &mut TestAppContext) {
    for (name, seed) in seeds() {
        let (view, cx) = window(true, cx);
        let flag = cx.update(|_, cx| view.update(cx, |view, _| seed(view)));
        let before = read_in(&view, &caller(), cx).unwrap();
        assert_eq!(open_in(&view, &caller(), cx), opened(true), "{name}");
        assert_eq!(read_in(&view, &caller(), cx).unwrap(), before, "{name}");
        if let Some(flag) = flag {
            assert!(!flag.load(Ordering::Acquire), "{name} was cancelled");
        }
    }
}

#[test]
fn a_wait_ends_on_a_final_state_a_refusal_or_the_deadline() {
    let report = || State::Report {
        last_removal: None,
        report: Box::new(crate::cleanup::Overview::new(&nothing_found(), &[])),
    };
    let failed = State::Failed {
        message: None,
        reason: FailureKind::Stopped,
    };
    let scanning = || State::Scanning { step: None };
    assert_eq!(
        answer(Ok((report(), shown(false))), false),
        Some(reply(report(), shown(false)))
    );
    assert_eq!(
        answer(Ok((failed.clone(), shown(false))), false),
        Some(reply(failed, shown(false)))
    );
    // Still going: keep waiting, until time runs out, then say how far.
    assert_eq!(answer(Ok((scanning(), shown(false))), false), None);
    assert_eq!(answer(Ok((State::Closed, shown(false))), false), None);
    assert_eq!(
        answer(Ok((scanning(), shown(true))), true),
        Some(reply(scanning(), shown(true)))
    );
    assert_eq!(
        answer(Ok((State::Closed, shown(false))), true),
        Some(reply(State::Closed, shown(false)))
    );
    let refused = Response::error(ErrorCode::Failed, "no");
    assert_eq!(answer(Err(refused.clone()), false), Some(refused));
}
