use super::*;
use crate::processes::{Entry, Row};
use core::prelude::v1::test;

fn listing(cpus: &[(u32, f32)]) -> Listing {
    Listing {
        rows: cpus
            .iter()
            .map(|&(pid, cpu)| Row {
                entry: Entry {
                    identity: Identity { pid, started: 1 },
                    parent: None,
                    name: format!("p{pid}"),
                    command: String::new(),
                    cpu: Some(cpu),
                    memory: 0,
                },
                depth: 0,
                foreground: false,
            })
            .collect(),
        hidden: 0,
        cpu: 0.,
        memory: 0,
    }
}

#[test]
fn samples_are_bounded_and_leave_with_their_process() {
    let mut history = History::default();
    let one = Identity { pid: 1, started: 1 };
    for step in 0..SAMPLES + 5 {
        history.record(&listing(&[(1, step as f32), (2, 1.)]));
    }
    let samples: Vec<f32> = history.cpu(one).collect();
    assert_eq!(samples.len(), SAMPLES);
    assert_eq!(samples.first().copied(), Some(5.));
    assert_eq!(samples.last().copied(), Some((SAMPLES + 4) as f32));
    history.record(&listing(&[(2, 1.)]));
    assert_eq!(history.cpu(one).count(), 0);
}

#[test]
fn half_a_minute_at_a_full_core_flags_a_hog() {
    let mut history = History::default();
    let one = Identity { pid: 1, started: 1 };
    for _ in 0..HOG_SAMPLES - 1 {
        history.record(&listing(&[(1, 99.)]));
    }
    assert!(!history.hog(one), "not yet long enough");
    history.record(&listing(&[(1, 120.)]));
    assert!(history.hog(one));
    history.record(&listing(&[(1, 40.)]));
    assert!(!history.hog(one), "a quieter sample ends it");
}
