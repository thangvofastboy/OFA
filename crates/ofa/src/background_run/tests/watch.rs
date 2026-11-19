use super::*;
use gpui::{AppContext as _, TestAppContext, VisualTestContext};

#[derive(Default)]
struct View {
    outcomes: Vec<Result<u32, Error>>,
    task: Option<Task<()>>,
}

impl gpui::Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        gpui::div()
    }
}

/// Advances the fake clock until `ended` holds, within a bounded wait for
/// the job's real thread.
fn tick_until(cx: &mut VisualTestContext, mut ended: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ended(cx) {
        assert!(Instant::now() < deadline, "the watch did not end in time");
        cx.executor().advance_clock(PROGRESS_CHECK);
        cx.run_until_parked();
        std::thread::yield_now();
    }
}

#[gpui::test]
fn done_is_called_once_and_the_loop_ends(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (view, cx) = cx.add_window_view(|_, _| View::default());
    let run = start(&SLOT, "test-watch", 0_u32, |_| 7_u32).unwrap();
    let progress = run.progress();
    view.update_in(cx, |view, window, cx| {
        view.task = Some(watch(run, window, cx, |view: &mut View, outcome, _, _| {
            view.outcomes.push(outcome);
        }));
    });

    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| !view.outcomes.is_empty())
    });
    for _ in 0..3 {
        cx.executor().advance_clock(PROGRESS_CHECK);
        cx.run_until_parked();
    }

    view.read_with(cx, |view, _| {
        assert_eq!(view.outcomes.len(), 1);
        assert!(matches!(view.outcomes[0], Ok(7)));
    });
    assert_eq!(Arc::strong_count(&progress), 1, "the loop dropped its run");
}

#[gpui::test]
fn the_loop_ends_when_the_view_is_gone(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let (view, cx) = cx.add_window_view(|_, _| View::default());
    let run = start(&SLOT, "test-watch-gone", 0_u32, move |_| {
        u32::from(wait.recv().is_ok())
    })
    .unwrap();
    let progress = run.progress();
    // A view other than the window's root, so dropping it releases it.
    let (child, task) = view.update_in(cx, |_, window, cx| {
        let child = cx.new(|_| View::default());
        let task = child.update(cx, |_, cx| {
            watch(run, window, cx, |_: &mut View, _, _, _| {})
        });
        (child, task)
    });
    let weak = child.downgrade();
    drop(child);
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());

    // The test and the still-blocked job hold the rest; the loop held one.
    tick_until(cx, |_| Arc::strong_count(&progress) == 2);
    drop(task);
    release.send(()).unwrap();
}
