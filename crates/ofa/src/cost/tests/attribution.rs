use super::*;
use crate::ledger::Worktree;
use attribute::{Repositories, common_dir, run_for};
use uuid::Uuid;

fn worktree(run: &str, path: &str) -> Worktree {
    Worktree {
        repo: Uuid::nil(),
        run: run.into(),
        path: path.into(),
    }
}

#[test]
fn a_directory_inside_a_run_worktree_is_that_runs_and_the_deepest_wins() {
    let worktrees = [
        worktree("outer", "/wt/app"),
        worktree("inner", "/wt/app/nested"),
        worktree("empty", ""),
    ];
    let run = |cwd| run_for(cwd, &worktrees).map(|w| w.run.as_str());
    assert_eq!(run("/wt/app"), Some("outer"));
    assert_eq!(run("/wt/app/"), Some("outer"));
    assert_eq!(run("/wt/app/src"), Some("outer"));
    assert_eq!(run("/wt/app/nested/x"), Some("inner"));
    // A sibling sharing the name's prefix is not inside it.
    assert_eq!(run("/wt/apple"), None);
    assert_eq!(run("/elsewhere"), None);
}

#[test]
fn a_linked_worktree_and_its_main_checkout_share_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("app");
    let common = main.join(".git");
    let linked_git = common.join("worktrees/feature");
    std::fs::create_dir_all(&linked_git).unwrap();
    std::fs::write(linked_git.join("commondir"), "../..\n").unwrap();
    let linked = dir.path().join("feature");
    std::fs::create_dir_all(linked.join("src")).unwrap();
    std::fs::write(
        linked.join(".git"),
        format!("gitdir: {}\n", linked_git.display()),
    )
    .unwrap();
    let canonical = std::fs::canonicalize(&common).unwrap();
    assert_eq!(common_dir(&main).unwrap(), canonical);
    assert_eq!(common_dir(&linked.join("src")).unwrap(), canonical);
    assert_eq!(common_dir(dir.path()), None);

    let mut repositories = Repositories::default();
    let expected = crate::orchestrator::Repository::Local(canonical).id();
    assert_eq!(
        repositories.of(&linked.join("src").to_string_lossy()),
        Some(expected)
    );
    assert_eq!(repositories.of(&main.to_string_lossy()), Some(expected));
    assert_eq!(repositories.of(&dir.path().to_string_lossy()), None);
}
