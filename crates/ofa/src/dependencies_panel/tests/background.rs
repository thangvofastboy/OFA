//! Sending a Herdr or plugin update to the background, and how its end is
//! reported. No test starts a real run: `busy` is set by hand and the end
//! is a made-up outcome.
use super::*;

const DONE: &str = "Herdr is updated. Restart the Herdr daemon to run the new version.";

/// Where the dialog is when the run ends.
#[derive(Clone, Copy, Debug)]
enum Open {
    Nothing,
    Dialog,
    OtherMenu,
}

struct Ending {
    toasts: usize,
    toast: Option<(String, Option<String>)>,
    page: Option<Page>,
    flash: bool,
    message: Option<String>,
}

fn end_run(
    cx: &mut TestAppContext,
    background: bool,
    open: Open,
    outcome: dependencies::Result<String>,
) -> Ending {
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.dependencies.report = Some(report());
            view.dependencies.busy = true;
            match open {
                Open::Nothing => {}
                Open::Dialog => view.open_dependencies(window, cx),
                Open::OtherMenu => {
                    view.open_menu(window, cx);
                }
            }
            view.dependencies_background = background;
            view.finish_dependency_action(outcome, window, cx);
            assert!(!view.dependencies.busy);
            assert!(!view.dependencies_background);
            let toasts = &view.endpoints[0].toasts.entries;
            Ending {
                toasts: toasts.len(),
                toast: toasts
                    .back()
                    .map(|(_, notice)| (notice.title.clone(), notice.body.clone())),
                page: view.menu.page,
                flash: view.flash.is_some(),
                message: view.dependencies.message.clone(),
            }
        })
    })
}

fn failure() -> dependencies::Result<String> {
    Err(dependencies::Error::Stopped)
}

#[gpui::test]
fn a_backgrounded_success_shows_the_actions_message(cx: &mut TestAppContext) {
    for open in [Open::Nothing, Open::OtherMenu] {
        let end = end_run(cx, true, open, Ok(DONE.into()));
        assert_eq!(end.toasts, 1, "{open:?}");
        assert_eq!(
            end.toast,
            Some(("Herdr and plugins".into(), Some(DONE.into())))
        );
        assert!(!end.flash);
        assert_eq!(end.message.as_deref(), Some(DONE));
    }
}

#[gpui::test]
fn a_backgrounded_failure_toasts_and_never_reopens_the_dialog(cx: &mut TestAppContext) {
    let reason = dependencies::Error::Stopped.to_string();
    let end = end_run(cx, true, Open::Nothing, failure());
    assert_eq!(end.toasts, 1);
    assert_eq!(
        end.toast,
        Some((
            "Herdr and plugins".into(),
            Some(format!("Update failed: {reason}"))
        ))
    );
    assert_eq!(end.page, None);
    assert!(!end.flash);
    // Behind another menu the toast waits for it to close.
    let end = end_run(cx, true, Open::OtherMenu, failure());
    assert_eq!(end.toasts, 1);
    assert_eq!(end.page, Some(Page::Menu));
    assert!(!end.flash);
}

#[gpui::test]
fn a_run_not_sent_away_ends_as_before(cx: &mut TestAppContext) {
    for open in [Open::Nothing, Open::OtherMenu] {
        let end = end_run(cx, false, open, Ok(DONE.into()));
        assert_eq!(end.toasts, 0, "{open:?}");
        assert!(!end.flash);
    }
    let end = end_run(cx, false, Open::Nothing, failure());
    assert_eq!(end.toasts, 0);
    assert_eq!(end.page, Some(Page::Dependencies));
    let end = end_run(cx, false, Open::OtherMenu, failure());
    assert_eq!(end.toasts, 0);
    assert_eq!(end.page, Some(Page::Menu));
    assert!(end.flash);
}

#[gpui::test]
fn the_open_dialog_shows_the_result_itself(cx: &mut TestAppContext) {
    for outcome in [Ok(DONE.to_owned()), failure()] {
        let end = end_run(cx, false, Open::Dialog, outcome);
        assert_eq!(end.toasts, 0);
        assert_eq!(end.page, Some(Page::Dependencies));
        assert!(!end.flash);
        assert!(end.message.is_some());
    }
}

#[gpui::test]
fn later_reads_run_in_background_only_while_an_update_runs(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::bind_keys(cx);
        let mut view = crate::sidebar::layout_tests::fixture_window(window, cx);
        view.dependencies.report = Some(report());
        view
    });
    cx.simulate_resize(size(px(900.), px(700.)));
    for busy in [false, true] {
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.dependencies.busy = busy;
                v.open_dependencies(window, cx);
            });
            window.draw(cx).clear(cx);
        });
        let later = cx.debug_bounds("dependencies-later").unwrap();
        cx.simulate_click(later.center(), Default::default());
        view.read_with(cx, |v, _| {
            assert_eq!(v.menu.page, None);
            assert_eq!(v.dependencies_background, busy);
        });
    }
    // Opening the dialog again takes the run back.
    cx.update(|window, cx| view.update(cx, |v, cx| v.open_dependencies(window, cx)));
    view.read_with(cx, |v, _| assert!(!v.dependencies_background));
}
