//! A parent's End question offers to end everything below it too, leaves
//! first, and says how many of them were asked to quit.
use super::*;

fn id(pid: u32) -> Identity {
    Identity { pid, started: 1 }
}

#[gpui::test]
fn a_branch_ends_from_its_leaves_up(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::bind_keys(cx);
        crate::sidebar::layout_tests::fixture_window(window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    let (watch, updates, commands) = Watch::fake();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.show_app_processes(watch, window, cx));
    });
    // The app (10), a server (20) with two children (21, 22), and a tool (30).
    updates
        .send(listing(&[(10, 0), (20, 1), (21, 2), (22, 2), (30, 1)]))
        .unwrap();
    let tick = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            view.update(cx, |v, cx| v.poll_app_processes(cx));
            crate::sidebar::layout_tests::full_draw(window, cx).clear(cx);
        })
    };
    tick(cx);
    std::thread::sleep(std::time::Duration::from_millis(300));
    tick(cx);

    // A leaf has nothing below it to offer.
    cx.update(|_, cx| view.update(cx, |v, cx| v.ask_end_app_process(id(30), cx)));
    tick(cx);
    assert!(cx.debug_bounds("app-processes-end-branch").is_none());

    cx.update(|_, cx| view.update(cx, |v, cx| v.ask_end_app_process(id(20), cx)));
    tick(cx);
    let branch = cx
        .debug_bounds("app-processes-end-branch")
        .unwrap()
        .center();
    cx.simulate_click(branch, Modifiers::default());
    assert_eq!(
        commands.try_recv().unwrap(),
        Command::Kill(vec![id(22), id(21), id(20)])
    );
    updates
        .send(Update::Killed(vec![
            (id(22), Outcome::Signalled),
            (id(21), Outcome::Refused(Refusal::Exited)),
            (id(20), Outcome::Signalled),
        ]))
        .unwrap();
    tick(cx);
    view.read_with(cx, |v, _| {
        let processes = v.menu.app_processes.as_ref().unwrap();
        assert_eq!(
            processes.report.as_deref(),
            Some("Asked 2 of 3 processes to quit.")
        );
    });
}
