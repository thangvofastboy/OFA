use crate::remote::timeline::TerminalTimeline;

#[test]
fn records_and_bounds_terminal_frames() {
    let mut timeline = TerminalTimeline::new(3);
    assert_eq!(timeline.len(), 0);
    assert!(timeline.is_empty());

    timeline.record("rev-1", "output 1", 80, 24);
    assert_eq!(timeline.len(), 1);
    assert_eq!(timeline.latest().unwrap().revision, "rev-1");

    // Same revision is deduplicated
    timeline.record("rev-1", "output 1 duplicate", 80, 24);
    assert_eq!(timeline.len(), 1);

    timeline.record("rev-2", "output 2", 80, 24);
    timeline.record("rev-3", "output 3", 80, 24);
    assert_eq!(timeline.len(), 3);
    assert_eq!(timeline.frame_at(0).unwrap().revision, "rev-1");

    // Adding 4th frame evicts the oldest
    timeline.record("rev-4", "output 4", 80, 24);
    assert_eq!(timeline.len(), 3);
    assert_eq!(timeline.frame_at(0).unwrap().revision, "rev-2");
    assert_eq!(timeline.frame_at(2).unwrap().revision, "rev-4");
}
