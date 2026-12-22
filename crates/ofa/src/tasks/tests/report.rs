use super::*;

fn wt(fixture: &Fixture, n: u32) -> PathBuf {
    fixture.home.join(format!("wt{n}"))
}

#[test]
fn done_is_stored_and_recorded() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "Build it")).unwrap();
    let reported = fixture.report("p2", done("Built on ofa/t2-code")).unwrap();
    assert_eq!(
        reported,
        Reported {
            cancelled: Vec::new(),
            id: 2,
            state: TaskState::Done,
        }
    );
    let child = fixture.task(2);
    assert_eq!(child.state, TaskState::Done);
    assert_eq!(child.report.as_deref(), Some("Built on ofa/t2-code"));
    assert_eq!(child.report_status, Some(ReportStatus::Done));
    assert!(!child.notice_delivered);
    assert_eq!(
        fixture.timeline(2),
        [TimelineKind::TaskSpawned, TimelineKind::TaskReported]
    );
    // A finished task's pane no longer names it.
    let again = fixture.report("p2", done("again")).unwrap_err();
    assert!(matches!(again, Error::NotTaskPane { .. }));
}

#[test]
fn only_a_task_pane_may_report_and_reports_are_bounded() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    let refused = fixture.report("p7", done("x")).unwrap_err();
    assert!(matches!(refused, Error::NotTaskPane { pane } if pane == "p7"));
    let huge = "x".repeat(crate::ledger::MAX_TEXT_BYTES + 1);
    let refused = fixture.report("p1", done(&huge)).unwrap_err();
    assert!(matches!(refused, Error::ReportTooLarge { .. }));
    assert_eq!(state(&fixture, 1), TaskState::Running);
}

#[test]
fn done_with_open_children_is_refused_with_their_ids() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "a")).unwrap();
    fixture.spawn("p1", kind("gemini", "b")).unwrap();
    let refused = fixture.report("p1", done("all done")).unwrap_err();
    assert!(
        matches!(&refused, Error::OpenChildren { id: 1, children } if *children == [2, 3]),
        "{refused:?}"
    );
    assert_eq!(state(&fixture, 1), TaskState::Running);
}

#[test]
fn cancel_children_cancels_the_open_subtree_and_stops_running_agents() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "a")).unwrap();
    fixture.spawn("p2", role("code", "nested")).unwrap();
    fixture.spawn("p1", kind("gemini", "waiting")).unwrap();
    let reported = fixture
        .report(
            "p1",
            ReportRequest {
                cancel_children: true,
                ..done("stopping early")
            },
        )
        .unwrap();
    assert_eq!(reported.cancelled, [2, 3, 4]);
    assert_eq!(reported.state, TaskState::Done);
    for id in [2, 3, 4] {
        assert_eq!(state(&fixture, id), TaskState::Cancelled);
    }
    let calls = fixture.calls();
    for pane in ["p2", "p3"] {
        assert!(calls.contains(&format!("agent send-keys {pane} esc")));
        assert!(calls.contains(&format!("agent send-keys {pane} ctrl+c")));
    }
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.starts_with("agent send-keys"))
            .count(),
        4
    );
}

#[test]
fn a_dirty_worktree_blocks_only_done() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    std::fs::write(wt(&fixture, 2).join("notes.txt"), "uncommitted").unwrap();
    let refused = fixture.report("p2", done("done")).unwrap_err();
    assert!(matches!(refused, Error::DirtyWorktree { id: 2 }));
    assert_eq!(state(&fixture, 2), TaskState::Running);
    let allowed = fixture
        .report(
            "p2",
            ReportRequest {
                allow_dirty: true,
                ..done("done anyway")
            },
        )
        .unwrap();
    assert_eq!(allowed.state, TaskState::Done);
}

#[test]
fn failed_goes_through_a_dirty_worktree_and_cancels_the_open_subtree() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    fixture.spawn("p2", role("code", "nested")).unwrap();
    std::fs::write(wt(&fixture, 1).join("scratch.txt"), "x").unwrap();
    let failed = fixture
        .report(
            "p1",
            ReportRequest {
                status: ReportStatus::Failed,
                ..done("gave up")
            },
        )
        .unwrap();
    assert_eq!(
        (failed.id, failed.state, failed.cancelled),
        (1, TaskState::Failed, vec![2, 3])
    );
    assert_eq!(fixture.task(1).report_status, Some(ReportStatus::Failed));
    let calls = fixture.calls();
    for id in [2, 3] {
        assert_eq!(state(&fixture, id), TaskState::Cancelled);
        assert!(calls.contains(&format!("agent send-keys p{id} ctrl+c")));
    }
    // Nothing more starts under the failed task.
    let refused = fixture.spawn("p2", role("code", "late")).unwrap_err();
    assert!(matches!(refused, Error::NotTaskPane { .. }), "{refused:?}");
}

#[test]
fn a_worktree_that_cannot_be_read_does_not_report_done() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    std::fs::remove_dir_all(wt(&fixture, 2)).unwrap();
    let refused = fixture.report("p2", done("done")).unwrap_err();
    assert!(matches!(refused, Error::Script { .. }), "{refused:?}");
    assert_eq!(state(&fixture, 2), TaskState::Running);
}

#[test]
fn a_large_change_reads_as_dirty() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    for n in 0..2000 {
        std::fs::write(wt(&fixture, 2).join(format!("file-{n:04}.txt")), "x").unwrap();
    }
    let refused = fixture.report("p2", done("done")).unwrap_err();
    assert!(matches!(refused, Error::DirtyWorktree { id: 2 }));
    // However large the change, the script prints one byte.
    let script = super::super::report::dirty_script(&wt(&fixture, 2).to_string_lossy());
    let output = Command::new("sh").arg("-c").arg(script).output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"d");
}

#[test]
fn committed_work_reports_done() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    let worktree = wt(&fixture, 2);
    std::fs::write(worktree.join("export.rs"), "fn export() {}\n").unwrap();
    git(&worktree, &["add", "export.rs"]);
    git(&worktree, &["commit", "-q", "-m", "export"]);
    assert_eq!(
        fixture.report("p2", done("committed")).unwrap().state,
        TaskState::Done
    );
}
