use super::*;

/// Every job carries the limit set when it was queued, so a capture or a
/// restore trims the checkout to the user's `checkpoint_limit`.
#[test]
fn jobs_keep_the_limit_the_window_set() {
    let mut checkpoints = Checkpoints::default();
    checkpoints.capture(feature(), "turn".into());
    checkpoints.set_limit(7);
    checkpoints.list(Checkout::new(Host::Ssh("box".into()), "/r/.git", Some("main")).unwrap());
    let keeps: Vec<(Request, usize)> = checkpoints
        .lanes
        .values()
        .flat_map(|lane| lane.queue.iter())
        .map(|job| (job.request.clone(), job.keep))
        .collect();
    assert!(keeps.contains(&(capture("turn"), KEEP)));
    assert!(keeps.contains(&(Request::List, 7)));
}
