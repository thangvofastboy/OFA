//! The `--list` listing: a closed pane's kind on the wire, and a bound.
use super::super::classify::Why;
use super::super::kinds::Kind;
use super::super::sample::{MAX_LISTED, Sample, Sampled};
use serde_json::json;

fn process(pid: u32) -> Sampled {
    Sampled::Process {
        age_secs: 700,
        memory: 0,
        name: "vite".into(),
        pid,
        why: Why::ClosedPane {
            kind: Kind::DevServer,
        },
    }
}

#[test]
fn a_closed_pane_names_its_kind() {
    let wire = serde_json::to_value(process(7)).unwrap();
    assert_eq!(wire["why"], json!("closed_pane"));
    assert_eq!(wire["kind"], json!("dev_server"));
    assert_eq!(serde_json::from_value::<Sampled>(wire).unwrap(), process(7));
}

#[test]
fn a_listing_names_at_most_its_bound() {
    let sample = Sample::of((0..MAX_LISTED as u32 + 5).map(process));
    assert_eq!(sample.candidates.len(), MAX_LISTED);
    assert_eq!(sample.more, 5);
    let small = Sample::of([process(1)]);
    assert_eq!((small.candidates.len(), small.more), (1, 0));
}
