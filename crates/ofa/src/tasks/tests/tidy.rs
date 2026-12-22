//! Cleaning up a tree's worktrees: only `done` and `cancelled` tasks whose
//! work Git proves merged and whose checkout loses nothing, judged again
//! just before each removal, and never forced.
use super::*;
use crate::merged_cleanup::Skip;
use crate::tasks::tidy::{self, Kept, Removed, Tidy, Verdict};

fn wt(fixture: &Fixture, n: u32) -> PathBuf {
    fixture.home.join(format!("wt{n}"))
}

fn idle(_: &Task) -> bool {
    false
}

fn scan(fixture: &Fixture, root: i64) -> Vec<Tidy> {
    fixture.with(|env| tidy::scan(env, root, idle)).unwrap()
}

fn verdict(fixture: &Fixture, id: i64) -> Verdict {
    scan(fixture, 1)
        .into_iter()
        .find(|row| row.id == id)
        .unwrap()
        .verdict
}

fn remove(fixture: &Fixture, rows: &[Tidy]) -> Vec<(i64, Removed)> {
    fixture
        .with(|env| tidy::remove(env, 1, rows, idle))
        .unwrap()
}

fn removals(fixture: &Fixture) -> Vec<String> {
    fixture
        .calls()
        .into_iter()
        .filter(|call| call.starts_with("worktree remove"))
        .collect()
}

/// Replaces `from` with `to` in the fake `herdr api snapshot` answer.
fn edit_snapshot(fixture: &Fixture, from: &str, to: &str) {
    let script = fixture.home.join(".local/bin/herdr");
    let text = std::fs::read_to_string(&script).unwrap();
    assert!(text.contains(from), "{from} is not in the snapshot");
    std::fs::write(&script, text.replace(from, to)).unwrap();
}

/// Makes the fake snapshot list task 2's workspace `w12` at `path`.
fn w12_at(fixture: &Fixture, path: &Path) {
    let path = serde_json::json!(path.to_string_lossy());
    edit_snapshot(
        fixture,
        r#""checkout_path":"/r/w12""#,
        &format!(r#""checkout_path":{path}"#),
    );
}

/// A root with one sub-task, task 2 in `wt2`, that reported done with
/// nothing committed.
fn done_child() -> Fixture {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    fixture.report("p2", done("nothing to change")).unwrap();
    fixture
}

/// Commits a file named `name` on task 2's branch, in `wt2`.
fn commit(fixture: &Fixture, name: &str) {
    let worktree = wt(fixture, 2);
    std::fs::write(worktree.join(name), "fn f() {}\n").unwrap();
    git(&worktree, &["add", name]);
    git(&worktree, &["commit", "-q", "-m", name]);
}

/// Merges task 2's branch into the supervisor's, in `wt1`.
fn merge_child(fixture: &Fixture) {
    let branch = fixture.task(2).branch.unwrap();
    git(&wt(fixture, 1), &["merge", "-q", "--ff-only", &branch]);
}

#[test]
fn a_merged_branch_is_removable_at_its_head() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    commit(&fixture, "export.rs");
    fixture.report("p2", done("committed")).unwrap();
    merge_child(&fixture);
    let rows = scan(&fixture, 1);
    // The running supervisor is not a candidate.
    assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), [2]);
    let task = fixture.task(2);
    assert_eq!(rows[0].branch, task.branch);
    assert_eq!(Some(rows[0].worktree.as_str()), task.worktree.as_deref());
    assert_eq!(
        rows[0].verdict,
        Verdict::Removable {
            head: fixture.commit(&task.branch.unwrap())
        }
    );
}

#[test]
fn an_unmerged_branch_is_kept() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    commit(&fixture, "export.rs");
    fixture.report("p2", done("committed")).unwrap();
    assert_eq!(verdict(&fixture, 2), Verdict::Kept(Kept::NotMerged));
}

#[test]
fn nothing_committed_needs_no_merge() {
    let fixture = done_child();
    let task = fixture.task(2);
    assert_eq!(
        verdict(&fixture, 2),
        Verdict::Removable {
            head: task.base.unwrap()
        }
    );
}

#[test]
fn uncommitted_files_are_kept() {
    let fixture = done_child();
    std::fs::write(wt(&fixture, 2).join("notes.txt"), "draft\n").unwrap();
    assert_eq!(
        verdict(&fixture, 2),
        Verdict::Kept(Kept::Skipped(Skip::Dirty))
    );
}

#[test]
fn ignored_files_only_the_checkout_has_are_kept() {
    let fixture = done_child();
    let info = fixture.repo.join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("exclude"), ".env\n").unwrap();
    std::fs::write(wt(&fixture, 2).join(".env"), "TOKEN=x\n").unwrap();
    assert_eq!(
        verdict(&fixture, 2),
        Verdict::Kept(Kept::Skipped(Skip::IgnoredFiles))
    );
}

#[test]
fn a_busy_agent_in_its_workspace_keeps_it() {
    let fixture = done_child();
    let rows = fixture
        .with(|env| tidy::scan(env, 1, |task: &Task| task.id == 2))
        .unwrap();
    assert_eq!(
        rows[0].verdict,
        Verdict::Kept(Kept::Skipped(Skip::AgentBusy))
    );
}

#[test]
fn a_task_an_open_task_starts_after_is_kept() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    let mut next = role("code", "b");
    next.after = Some(2);
    fixture.spawn("p1", next).unwrap();
    fixture.report("p2", done("nothing to change")).unwrap();
    assert!(!fixture.task(3).state.is_terminal());
    assert_eq!(verdict(&fixture, 2), Verdict::Kept(Kept::Needed { by: 3 }));
}

#[test]
fn a_checkout_on_another_branch_fails_its_check_and_stays() {
    let fixture = done_child();
    git(&wt(&fixture, 2), &["checkout", "-q", "-b", "elsewhere"]);
    let rows = scan(&fixture, 1);
    assert_eq!(rows[0].verdict, Verdict::Kept(Kept::CheckFailed));
    let confirmed = Tidy {
        verdict: Verdict::Removable {
            head: fixture.task(2).base.unwrap(),
        },
        ..rows[0].clone()
    };
    let removed = remove(&fixture, &[confirmed]);
    assert!(
        matches!(removed.as_slice(), [(2, Removed::Kept(Kept::CheckFailed))]),
        "{removed:?}"
    );
    assert!(removals(&fixture).is_empty());
}

#[test]
fn a_cancelled_task_is_a_candidate() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    fixture.with(|env| cancel(env, 2)).unwrap();
    assert_eq!(state(&fixture, 2), TaskState::Cancelled);
    let task = fixture.task(2);
    assert_eq!(
        verdict(&fixture, 2),
        Verdict::Removable {
            head: task.base.unwrap()
        }
    );
}

#[test]
fn a_task_on_a_host_or_without_a_workspace_is_kept() {
    let fixture = done_child();
    let tree = fixture.store().tasks_of_root(1).unwrap();
    let judged = |task: Task| fixture.with(|env| tidy::judge(env, &tree, &task, &idle));
    let on_host = Task {
        host: Some("box".into()),
        ..fixture.task(2)
    };
    assert_eq!(judged(on_host), Verdict::Kept(Kept::OnHost));
    let closed = Task {
        workspace: None,
        ..fixture.task(2)
    };
    assert_eq!(judged(closed), Verdict::Kept(Kept::WorkspaceClosed));
}

#[test]
fn failed_tasks_keep_their_worktrees_unlisted() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    let failed = ReportRequest {
        status: ReportStatus::Failed,
        ..done("could not")
    };
    fixture.report("p2", failed).unwrap();
    assert_eq!(state(&fixture, 2), TaskState::Failed);
    assert!(scan(&fixture, 1).is_empty());
}

#[test]
fn only_a_root_is_scanned_or_cleaned() {
    let fixture = done_child();
    fixture.with(|env| {
        assert!(matches!(
            tidy::scan(env, 2, idle),
            Err(Error::NotRoot { id: 2 })
        ));
        assert!(matches!(
            tidy::scan(env, 9, idle),
            Err(Error::NotFound { id: 9 })
        ));
        assert!(matches!(
            tidy::remove(env, 2, &[], idle),
            Err(Error::NotRoot { id: 2 })
        ));
    });
}

#[test]
fn removal_is_never_forced_and_forgets_the_worktree() {
    let fixture = done_child();
    w12_at(&fixture, &wt(&fixture, 2));
    let rows = scan(&fixture, 1);
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(removed.as_slice(), [(2, Removed::Ok)]),
        "{removed:?}"
    );
    assert_eq!(removals(&fixture), ["worktree remove --workspace w12"]);
    assert!(
        fixture
            .calls()
            .iter()
            .all(|call| !call.contains("--force") && !call.contains("--trust-repository"))
    );
    let task = fixture.task(2);
    assert_eq!(task.worktree, None);
    assert_eq!(task.workspace, None);
    assert!(task.branch.is_some());
    assert!(
        fixture
            .timeline(2)
            .contains(&TimelineKind::TaskWorktreeRemoved)
    );
    // Nothing offers the checkout again.
    assert!(scan(&fixture, 1).is_empty());
}

#[test]
fn a_head_that_moved_after_the_scan_is_kept() {
    let fixture = done_child();
    let rows = scan(&fixture, 1);
    // Still merged, but not the commit the user confirmed.
    commit(&fixture, "later.rs");
    merge_child(&fixture);
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(
            removed.as_slice(),
            [(2, Removed::Kept(Kept::Skipped(Skip::HeadMoved)))]
        ),
        "{removed:?}"
    );
    assert!(removals(&fixture).is_empty());
    assert!(fixture.task(2).worktree.is_some());
}

#[test]
fn a_checkout_that_gained_files_after_the_scan_is_kept() {
    let fixture = done_child();
    let rows = scan(&fixture, 1);
    std::fs::write(wt(&fixture, 2).join("notes.txt"), "draft\n").unwrap();
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(
            removed.as_slice(),
            [(2, Removed::Kept(Kept::Skipped(Skip::Dirty)))]
        ),
        "{removed:?}"
    );
    assert!(removals(&fixture).is_empty());
}

#[test]
fn only_confirmed_removable_rows_of_the_tree_are_removed() {
    let fixture = done_child();
    let mut rows = scan(&fixture, 1);
    let kept = Tidy {
        verdict: Verdict::Kept(Kept::NotMerged),
        ..rows[0].clone()
    };
    let stranger = Tidy {
        id: 9,
        ..rows[0].clone()
    };
    rows = vec![kept, stranger];
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(removed.as_slice(), [(9, Removed::Gone)]),
        "{removed:?}"
    );
    assert!(removals(&fixture).is_empty());
}

#[test]
fn a_refused_removal_keeps_the_ledger_as_it_was() {
    let fixture = Fixture::new("worktree remove");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    fixture.report("p2", done("nothing to change")).unwrap();
    w12_at(&fixture, &wt(&fixture, 2));
    let rows = scan(&fixture, 1);
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(
            removed.as_slice(),
            [(2, Removed::Failed(Error::Script { .. }))]
        ),
        "{removed:?}"
    );
    assert!(fixture.task(2).worktree.is_some());
    assert!(
        !fixture
            .timeline(2)
            .contains(&TimelineKind::TaskWorktreeRemoved)
    );
}

#[test]
fn a_cancelled_cleanup_removes_nothing_more() {
    let fixture = done_child();
    let rows = scan(&fixture, 1);
    let removed = fixture
        .with_cancel(&AtomicBool::new(true), |env| {
            tidy::remove(env, 1, &rows, idle)
        })
        .unwrap();
    assert!(removed.is_empty(), "{removed:?}");
    assert!(removals(&fixture).is_empty());
}

#[test]
fn a_workspace_id_herdr_reused_for_another_checkout_is_kept() {
    let fixture = done_child();
    w12_at(&fixture, &fixture.repo);
    let rows = scan(&fixture, 1);
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(
            removed.as_slice(),
            [(2, Removed::Kept(Kept::WorkspaceMoved))]
        ),
        "{removed:?}"
    );
    assert!(removals(&fixture).is_empty());
    assert!(wt(&fixture, 2).exists());
    assert!(fixture.task(2).worktree.is_some());
}

/// Makes the fake snapshot no longer list task 2's workspace `w12`, as
/// Herdr forgets a workspace once its last pane exits.
fn forget_w12(fixture: &Fixture) {
    edit_snapshot(
        fixture,
        r#""workspace_id":"w12""#,
        r#""workspace_id":"w99""#,
    );
}

#[test]
fn a_workspace_herdr_no_longer_lists_is_removed_with_git() {
    let fixture = done_child();
    forget_w12(&fixture);
    let rows = scan(&fixture, 1);
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(removed.as_slice(), [(2, Removed::Ok)]),
        "{removed:?}"
    );
    assert!(removals(&fixture).is_empty());
    assert!(!wt(&fixture, 2).exists());
    let task = fixture.task(2);
    assert_eq!(task.worktree, None);
    assert_eq!(task.workspace, None);
    // The branch stays, at the commit the task started from.
    let branch = format!("refs/heads/{}", task.branch.unwrap());
    assert_eq!(fixture.commit(&branch), task.base.unwrap());
    assert!(
        fixture
            .timeline(2)
            .contains(&TimelineKind::TaskWorktreeRemoved)
    );
    assert!(scan(&fixture, 1).is_empty());
}

#[test]
fn a_gone_workspace_checkout_that_gained_files_is_kept() {
    let fixture = done_child();
    forget_w12(&fixture);
    let rows = scan(&fixture, 1);
    std::fs::write(wt(&fixture, 2).join("notes.txt"), "draft\n").unwrap();
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(
            removed.as_slice(),
            [(2, Removed::Kept(Kept::Skipped(Skip::Dirty)))]
        ),
        "{removed:?}"
    );
    assert!(removals(&fixture).is_empty());
    assert!(wt(&fixture, 2).join("notes.txt").exists());
    assert!(fixture.task(2).worktree.is_some());
}

#[test]
fn git_refusing_a_gone_workspace_checkout_keeps_the_ledger() {
    let fixture = done_child();
    forget_w12(&fixture);
    let rows = scan(&fixture, 1);
    // Git refuses a locked checkout without --force; the probe does not see
    // the lock.
    let worktree = wt(&fixture, 2);
    git(
        &fixture.repo,
        &["worktree", "lock", &worktree.to_string_lossy()],
    );
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(removed.as_slice(), [(2, Removed::Failed(_))]),
        "{removed:?}"
    );
    assert!(worktree.exists());
    assert!(fixture.task(2).worktree.is_some());
    assert!(
        !fixture
            .timeline(2)
            .contains(&TimelineKind::TaskWorktreeRemoved)
    );
}

#[test]
fn a_checkout_herdr_reopened_under_another_id_is_kept() {
    let fixture = done_child();
    w12_at(&fixture, &wt(&fixture, 2));
    forget_w12(&fixture);
    let rows = scan(&fixture, 1);
    let removed = remove(&fixture, &rows);
    assert!(
        matches!(
            removed.as_slice(),
            [(2, Removed::Kept(Kept::WorkspaceMoved))]
        ),
        "{removed:?}"
    );
    assert!(removals(&fixture).is_empty());
    assert!(wt(&fixture, 2).exists());
    assert!(fixture.task(2).worktree.is_some());
}
