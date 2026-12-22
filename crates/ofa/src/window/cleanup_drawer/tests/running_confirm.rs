//! The confirmation names a gone folder from the daemon's label cleaned and
//! clipped, so no control or bidi character disguises what is stopped.
use super::running_ticks::unit;
use super::*;
use crate::cleanup::Why;

#[test]
fn the_confirmation_cleans_and_clips_the_gone_folder() {
    let folder = format!("/home/u/gone\u{202e}fdp.exe\u{1b}[2J{}", "x".repeat(4096));
    let gone = Why::Orphaned {
        in_work_tree: false,
    };
    let found = report(local_docker(DockerItems {
        offered: vec![unit("gone", &folder, vec![gone, Why::Idle])],
        ..DockerItems::default()
    }));
    let listing = Listing::new(&found, &[]);
    let [(name, count, Some(shown))] = &listing.running_chosen()[..] else {
        panic!("{:?}", listing.running_chosen());
    };
    assert_eq!((name.as_str(), *count), ("gone", 2));
    assert!(shown.starts_with("/home/u/gone fdp.exe [2J"), "{shown}");
    assert!(!shown.chars().any(|c| c.is_control() || c == '\u{202e}'));
    assert!(shown.chars().count() <= 200, "{}", shown.chars().count());
}
