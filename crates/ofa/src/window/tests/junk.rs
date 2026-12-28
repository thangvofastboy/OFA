//! A junk clean up from the windows' side: what its toast says, and that
//! it starts only beside this machine's verified daemon.
use super::*;
use crate::{
    housekeeping::{Trigger, state::SkipReason},
    junk::Report,
    window::junk::{junk_running, report_text, start_junk_run},
};

#[test]
fn the_toast_says_what_was_stopped_freed_and_left() {
    assert_eq!(report_text(&Report::default()), None, "nothing, no toast");
    let report = Report {
        forced: 1,
        left: 1,
        memory: 3 * 1024 * 1024,
        stopped: 2,
        units_left: 1,
        units_stopped: 1,
        ..Report::default()
    };
    let text = report_text(&report).unwrap();
    assert!(text.starts_with("Stopped 3 processes, freeing "), "{text}");
    assert!(text.contains("Stopped 1 Docker projects."), "{text}");
    assert!(text.ends_with("2 left running."), "{text}");
    let cancelled = Report {
        cancelled: true,
        ..Report::default()
    };
    assert_eq!(report_text(&cancelled).as_deref(), Some("Cancelled."));
}

/// Without a window on this machine's verified daemon nothing looks, and
/// nothing is left marked as looking.
#[gpui::test]
fn it_refuses_without_a_verified_local_daemon(cx: &mut gpui::TestAppContext) {
    let _window = cx.add_window(fixture_window);
    let started = cx.update(|cx| start_junk_run(Trigger::RunNow, cx));
    assert_eq!(started, Err(SkipReason::NoLocalPeer));
    assert!(!junk_running());
}
