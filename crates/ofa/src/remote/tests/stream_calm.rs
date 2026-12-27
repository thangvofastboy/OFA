use crate::remote::stream::Calm;
use std::time::Instant;

/// Runs `ticks` ticks of a still screen and returns which of them sampled.
fn still(calm: &mut Calm, ticks: usize, input: Option<Instant>) -> Vec<bool> {
    (0..ticks)
        .map(|_| {
            let due = calm.due(input);
            if due {
                calm.unchanged();
            }
            due
        })
        .collect()
}

#[test]
fn a_still_screen_is_sampled_on_fewer_ticks_after_a_few_unchanged_samples() {
    let mut calm = Calm::default();
    assert!(still(&mut calm, 5, None).iter().all(|due| *due));
    let calmer = still(&mut calm, 12, None);
    let sampled = calmer.iter().filter(|due| **due).count();
    // Fewer samples, not none: new output still reaches the phone soon.
    assert!(sampled > 0 && sampled <= 4, "{calmer:?}");
    assert!(!calmer[0], "the first calm tick still sampled");
}

#[test]
fn a_change_samples_every_tick_again() {
    let mut calm = Calm::default();
    still(&mut calm, 20, None);
    calm.changed();
    assert!(still(&mut calm, 5, None).iter().all(|due| *due));
}

#[test]
fn input_from_the_phone_is_sampled_on_the_very_next_tick() {
    let mut calm = Calm::default();
    still(&mut calm, 20, None);
    let typed = Some(Instant::now());
    // The echo of what the phone typed is not held back by the calm.
    assert!(calm.due(typed));
    assert!(still(&mut calm, 4, typed).iter().all(|due| *due));
    // The same input seen again does not hold every tick forever.
    assert!(still(&mut calm, 12, typed).contains(&false));
}
