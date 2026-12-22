//! A tree's usage: the counts placement enforces, and the spend the cost
//! scanner attributes to its tasks' runs through the worktrees each launch
//! records.
use super::*;
use crate::ledger::{CostSample, Tokens, Worktree};

fn spent(key: &str, cwd: &str, run: Option<&Worktree>, cost: i64) -> CostSample {
    CostSample {
        source: "claude",
        dedupe_key: key.into(),
        at: chrono::Utc::now(),
        model: "m".into(),
        cwd: Some(cwd.into()),
        host: None,
        repo: run.map(|worktree| worktree.repo),
        run: run.map(|worktree| worktree.run.clone()),
        tokens: Tokens::default(),
        cost_micro_usd: cost,
    }
}

/// The recorded worktree holding `cwd`, as the cost scanner looks it up.
fn holding<'a>(cwd: &str, worktrees: &'a [Worktree]) -> Option<&'a Worktree> {
    worktrees
        .iter()
        .find(|worktree| Path::new(cwd).starts_with(&worktree.path))
}

#[test]
fn a_launch_records_its_run_so_spend_in_its_worktree_counts_for_the_tree() {
    let fixture = Fixture::new("");
    // Read before the run was recorded: it joins the run later.
    let early = fixture.home.join("wt1/src").to_string_lossy().into_owned();
    fixture
        .store()
        .record_scan(&[spent("k0", &early, None, 200)], &[])
        .unwrap();

    let root = fixture.root(limits(2, 4, 1)).id;
    let child = fixture
        .spawn("p1", kind("claude", "Write the tests"))
        .unwrap();
    let mut store = fixture.store();
    let worktrees = store.worktrees().unwrap();
    let repo = repository_id(None, &fixture.task(root).repo).unwrap();
    for id in [root, child.id] {
        let task = fixture.task(id);
        assert!(worktrees.contains(&Worktree {
            repo,
            run: run_key(id),
            path: task.worktree.clone().unwrap(),
        }));
        let meta = store.meta(Some(repo), &run_key(id)).unwrap().unwrap().meta;
        assert_eq!(meta.branch, task.branch);
        assert_eq!(meta.host, None);
    }

    // A line read in the child's worktree lands on `task-<id>`.
    let late = fixture.home.join("wt2/lib").to_string_lossy().into_owned();
    let run = holding(&late, &worktrees).unwrap();
    assert_eq!(run.run, run_key(child.id));
    store
        .record_scan(&[spent("k1", &late, Some(run), 100)], &[])
        .unwrap();
    for cwd in store.unattributed_cwds(None, 10).unwrap() {
        let run = holding(&cwd, &worktrees).unwrap();
        assert_eq!(run.run, run_key(root));
        store.attribute_cwd(None, &cwd, run).unwrap();
    }
    // Another run of the repository is not the tree's.
    let other = Worktree {
        repo,
        run: "r9".into(),
        path: "/elsewhere".into(),
    };
    store
        .record_scan(&[spent("k2", "/elsewhere", Some(&other), 5000)], &[])
        .unwrap();

    let used = fixture.with(|env| usage(env, root)).unwrap();
    assert_eq!(
        used,
        TreeUsage {
            running: 1,
            total: 1,
            spend_micro_usd: 300,
        }
    );
    // Any task of the tree names it.
    assert_eq!(fixture.with(|env| usage(env, child.id)).unwrap(), used);
}

#[test]
fn usage_of_no_such_task_is_refused() {
    let fixture = Fixture::new("");
    fixture.root(limits(2, 4, 1));
    assert!(matches!(
        fixture.with(|env| usage(env, 99)),
        Err(Error::NotFound { id: 99 })
    ));
}
