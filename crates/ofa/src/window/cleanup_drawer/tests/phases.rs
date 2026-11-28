use super::*;
use crate::{
    cleanup::{Phase, Step},
    progress::Progress,
};

fn bar(phase: Phase, done: usize, total: usize) -> (String, Progress) {
    rows::scanning(Some(Step { done, phase, total }))
}

#[test]
fn the_bar_fills_across_the_stepped_phases_in_order() {
    let mut last = -1.;
    for phase in Phase::STEPPED {
        for (done, total) in [(0, 2), (1, 2), (2, 2)] {
            let Progress::Working(fraction) = bar(*phase, done, total).1 else {
                panic!("{phase:?} has no fraction");
            };
            assert!(fraction >= last && fraction <= 1., "{phase:?}: {fraction}");
            last = fraction;
        }
    }
}

#[test]
fn the_later_phases_are_named_and_one_without_steps_has_a_busy_bar() {
    for (phase, label) in [
        (
            Phase::Home,
            "Scanning\u{2026} your caches and temp files (1/2)",
        ),
        (
            Phase::System,
            "Scanning\u{2026} system caches, packages and logs (1/2)",
        ),
    ] {
        let (text, progress) = bar(phase, 0, 2);
        assert_eq!(text, label);
        if !Phase::STEPPED.contains(&phase) {
            assert_eq!(progress, Progress::Busy);
        }
    }
}
