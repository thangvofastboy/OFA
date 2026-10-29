use super::*;
use crate::processes::Entry;
use core::prelude::v1::test;

fn row(pid: u32, depth: usize, cpu: f32, memory: u64) -> Row {
    Row {
        entry: Entry {
            identity: Identity { pid, started: 1 },
            parent: None,
            name: format!("p{pid}"),
            command: String::new(),
            cpu: Some(cpu),
            memory,
        },
        depth,
        foreground: false,
    }
}

/// app(1) > a(2) > a1(4), and app(1) > b(3).
fn rows() -> Vec<Row> {
    vec![
        row(1, 0, 1., 100),
        row(2, 1, 5., 10),
        row(4, 2, 0., 5),
        row(3, 1, 9., 50),
    ]
}

fn pids(rows: &[Row], shown: &[Shown]) -> Vec<u32> {
    shown
        .iter()
        .map(|shown| rows[shown.index].entry.identity.pid)
        .collect()
}

#[test]
fn the_tree_keeps_its_listed_order_and_marks_parents() {
    let rows = rows();
    let shown = shown(&rows, Sort::default(), &HashSet::new(), "");
    assert_eq!(pids(&rows, &shown), [1, 2, 4, 3]);
    assert!(shown[0].parent && shown[1].parent);
    assert!(!shown[2].parent && !shown[3].parent);
}

#[test]
fn a_sort_orders_each_parents_children_and_keeps_them_under_it() {
    let rows = rows();
    let cpu = Sort {
        column: Column::Cpu,
        descending: true,
    };
    assert_eq!(
        pids(&rows, &shown(&rows, cpu, &HashSet::new(), "")),
        [1, 3, 2, 4]
    );
    let memory = Sort {
        column: Column::Memory,
        descending: false,
    };
    assert_eq!(
        pids(&rows, &shown(&rows, memory, &HashSet::new(), "")),
        [1, 2, 4, 3]
    );
}

#[test]
fn a_collapsed_parent_hides_its_descendants() {
    let rows = rows();
    let folded: HashSet<Identity> = [Identity { pid: 2, started: 1 }].into();
    let shown = shown(&rows, Sort::default(), &folded, "");
    assert_eq!(pids(&rows, &shown), [1, 2, 3]);
    assert!(shown[1].collapsed);
}

#[test]
fn header_clicks_flip_then_go_back_to_the_tree() {
    let cpu = Sort::default().clicked(Column::Cpu);
    assert_eq!(
        cpu,
        Sort {
            column: Column::Cpu,
            descending: true
        }
    );
    let cpu = cpu.clicked(Column::Cpu);
    assert!(!cpu.descending);
    assert_eq!(cpu.clicked(Column::Cpu), Sort::default());
    let name = Sort::default().clicked(Column::Name);
    assert!(!name.descending);
}

#[test]
fn a_filter_keeps_matches_and_their_parents_unfolded() {
    let rows = rows();
    let folded: HashSet<Identity> = [Identity { pid: 2, started: 1 }].into();
    // p4 is under p2, which is folded: the filter opens the way to it.
    let shown = shown(&rows, Sort::default(), &folded, "P4");
    assert_eq!(pids(&rows, &shown), [1, 2, 4]);
    assert!(!shown[1].collapsed);
    assert_eq!(
        pids(&rows, &super::shown(&rows, Sort::default(), &folded, "3")),
        [1, 3]
    );
    assert!(super::shown(&rows, Sort::default(), &folded, "nothing").is_empty());
}
