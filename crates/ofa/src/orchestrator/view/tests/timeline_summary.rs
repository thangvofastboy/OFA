//! A run's summary is shown only under the run it summarized.
use super::super::timeline::{Summary, Timeline, summary_of_current_run};

fn timeline(wanted: &str, loaded: &str, summary_run: &str) -> Timeline {
    let mut timeline = Timeline::default();
    timeline.wanted = Some(wanted.to_owned());
    timeline.loaded = Some(loaded.to_owned());
    timeline.summary_run = Some(summary_run.to_owned());
    timeline.summary = Some(Summary::Done("it passed".into()));
    timeline
}

#[test]
fn a_summary_shows_under_the_run_it_was_asked_for() {
    let same = timeline("r1", "r1", "r1");
    assert!(
        matches!(summary_of_current_run(&same), Some(Summary::Done(text)) if text == "it passed")
    );
}

#[test]
fn an_earlier_runs_summary_is_never_shown_under_the_open_run() {
    let switched = timeline("r2", "r2", "r1");
    assert!(summary_of_current_run(&switched).is_none());
    let loading = timeline("r2", "r1", "r1");
    assert!(summary_of_current_run(&loading).is_none());
}
