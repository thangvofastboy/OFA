//! Each removable line names its own item, even among equal twins and
//! entries `Report::items` leaves out.
use super::*;

#[test]
fn every_line_names_its_own_item_even_among_twins() {
    let image = fixtures::Image {
        id: "sha256:twin".into(),
        size: Some(1 << 20),
    };
    let mut report = report(local_docker(DockerItems {
        // Zero is never offered, so its line names no item.
        build_cache: Some(0),
        images: vec![image.clone(), image],
        ..DockerItems::default()
    }));
    let twin = cache("/w/app", "target", CacheSize::Exact(2048));
    report.caches.found = vec![twin.clone(), twin];
    report.worktrees.workspaces = vec![
        kept("busy", "/w/busy", Kept::CheckFailed),
        removable("done", "/w/done"),
    ];
    report.worktrees.prune = vec![
        fixtures::Prune {
            entries: Vec::new(),
            repo: "/w/empty".into(),
        },
        fixtures::Prune {
            entries: vec!["worktrees/x: gone".into()],
            repo: "/w/app".into(),
        },
    ];
    let items = report.items();
    let groups = rows::groups(&report, &[]);
    let lines: Vec<&rows::Line> = groups.iter().flat_map(|group| &group.lines).collect();
    let named: Vec<usize> = lines.iter().filter_map(|line| line.item).collect();

    let mut unique = named.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), named.len(), "{named:?}");
    assert_eq!(named.len(), items.len());
    for line in lines.iter().filter(|line| line.item.is_some()) {
        let item = &items[line.item.unwrap()];
        assert_eq!(rows::label(item.target()), line.label);
    }
    let without: Vec<&str> = lines
        .iter()
        .filter(|line| line.item.is_none())
        .map(|line| line.label.as_str())
        .collect();
    assert_eq!(without, ["busy", "/w/empty", "Build cache"]);
}
