use super::*;
use crate::cleanup::worktrees::{
    Job, Kept, Listed, WorktreeState, judge, list, parse_list, parse_prune, prune_preview,
    unmanaged,
};
use crate::merged_cleanup::{Candidate, Report, Skip};
use herdr_client::protocol::AgentStatus;

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn job(focused: bool) -> Job {
    let snapshot = crate::sidebar::layout_tests::snapshot(7);
    let mut workspace = snapshot.workspaces[4].clone();
    workspace.agent_status = AgentStatus::Idle;
    Job {
        candidate: Candidate {
            workspace: workspace.workspace_id.clone(),
            input: crate::pull_request::workspace_input(
                &workspace,
                &crate::pull_request::Origin::Local,
            )
            .unwrap(),
            number: 8,
            head: HEAD.into(),
        },
        focused,
        workspace,
    }
}

fn clean() -> Report {
    Report {
        head: HEAD.into(),
        ..Report::default()
    }
}

#[test]
fn merged_cleanups_rules_decide_and_each_refusal_is_kept_with_its_reason() {
    assert_eq!(judge(&job(false), Ok(&clean())), WorktreeState::Removable);
    let cases = [
        (
            Report {
                dirty: true,
                ..clean()
            },
            Skip::Dirty,
        ),
        (
            Report {
                ignored: true,
                ..clean()
            },
            Skip::IgnoredFiles,
        ),
        (
            Report {
                head: "f".repeat(40),
                ..clean()
            },
            Skip::HeadMoved,
        ),
        (
            Report {
                archive: true,
                ..clean()
            },
            Skip::ArchiveScript,
        ),
    ];
    for (report, skip) in cases {
        assert_eq!(
            judge(&job(false), Ok(&report)),
            WorktreeState::Kept(Kept::Skip(skip))
        );
    }
    let mut busy = job(false);
    busy.workspace.agent_status = AgentStatus::Working;
    assert_eq!(
        judge(&busy, Ok(&clean())),
        WorktreeState::Kept(Kept::Skip(Skip::AgentBusy))
    );
    assert_eq!(
        judge(&job(false), Err(&crate::Error::StaleWorkspace)),
        WorktreeState::Kept(Kept::CheckFailed)
    );
}

#[test]
fn a_focused_worktree_with_an_archive_script_is_still_kept() {
    // `decide` asks for a focused workspace before it looks at the archive
    // script; the drawer must not take that as removable.
    let archive = Report {
        archive: true,
        ..clean()
    };
    assert_eq!(
        judge(&job(true), Ok(&archive)),
        WorktreeState::Kept(Kept::Skip(Skip::ArchiveScript))
    );
}

const LIST: &[u8] = b"worktree /src/app\0HEAD aaaa\0branch refs/heads/main\0\0\
worktree /src/app/.worktrees/feat\0HEAD bbbb\0branch refs/heads/feat\0\0\
worktree /src/app/.worktrees/old\0HEAD cccc\0branch refs/heads/old\0prunable gitdir file points to non-existent location\0\0\
worktree /src/app/.worktrees/probe\0HEAD dddd\0detached\0locked\0\0\
worktree /src/app/.worktrees/in-use\0HEAD eeee\0detached\0\0\
worktree /src/bare.git\0bare\0\0";

#[test]
fn the_porcelain_list_reads_every_kind_of_entry() {
    let listed = parse_list(LIST);
    assert_eq!(listed.len(), 6);
    assert_eq!(listed[0].path, "/src/app");
    assert_eq!(listed[0].branch.as_deref(), Some("main"));
    assert_eq!(
        listed[2].prunable.as_deref(),
        Some("gitdir file points to non-existent location")
    );
    assert!(listed[3].detached && listed[3].locked && listed[3].branch.is_none());
    assert!(listed[5].bare);
    // A path that is not UTF-8 drops its entry only.
    let odd = b"worktree /src/\xff\0HEAD a\0\0worktree /src/ok\0HEAD b\0\0";
    assert_eq!(
        parse_list(odd),
        [Listed {
            path: "/src/ok".into(),
            ..Listed::default()
        }]
    );
}

#[test]
fn unmanaged_worktrees_skip_the_main_one_bare_ones_and_those_herdr_uses() {
    let listed = parse_list(LIST);
    let workspace = Path::new("/src/app/.worktrees/in-use/crates");
    let found: Vec<&str> = unmanaged(&listed, &["feat"], &[workspace])
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(
        found,
        ["/src/app/.worktrees/old", "/src/app/.worktrees/probe"]
    );
}

#[test]
fn the_prune_preview_reads_gits_lines() {
    let stderr =
        "Removing worktrees/old: gitdir file points to non-existent location\nwarning: x\n";
    assert_eq!(
        parse_prune(stderr),
        ["worktrees/old: gitdir file points to non-existent location"]
    );
    assert!(parse_prune("").is_empty());
}

#[test]
fn previewing_a_prune_on_a_real_repository_changes_nothing() {
    let (temp, root) = repo();
    let gone = temp.path().canonicalize().unwrap().join("gone");
    let gone_text = gone.to_str().unwrap();
    git_in(&root, &["worktree", "add", "-q", "-b", "gone", gone_text]);
    fs::remove_dir_all(&gone).unwrap();
    let key = git_in(
        &root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let key = key.trim();

    let listed = list(key).unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[1].path, gone_text);
    assert!(listed[1].prunable.is_some());

    let prune = prune_preview(key).unwrap();
    assert_eq!(prune.repo, key);
    assert_eq!(prune.entries.len(), 1, "{prune:?}");
    assert!(prune.entries[0].starts_with("worktrees/gone"));
    // The metadata is still there; only the preview ran.
    assert!(root.join(".git/worktrees/gone").exists());
    assert_eq!(list(key).unwrap().len(), 2);
}
