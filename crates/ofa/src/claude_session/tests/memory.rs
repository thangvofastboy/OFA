//! Which memory files and skills a session counts, and their bounds.
use super::*;
use crate::claude_session::memory::{SizedFile, memory_files, repo_root, skills};

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "x".repeat(bytes)).unwrap();
}

/// The files found inside the test's own folder: the walk goes up to `/`,
/// where this machine's own files are none of the test's business.
fn inside(dir: &Path, found: Vec<SizedFile>) -> Vec<SizedFile> {
    found
        .into_iter()
        .filter(|file| file.path.starts_with(dir))
        .collect()
}

#[test]
fn memory_runs_from_the_config_and_project_index_up_the_cwd_to_the_top() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let repo = dir.path().join("outer/repo");
    let cwd = repo.join("sub");
    let project = dir.path().join("projects/-repo-sub");
    write(&config.join("CLAUDE.md"), 400);
    write(&config.join("rules/style.md"), 16);
    write(&config.join("rules/notes.txt"), 999);
    fs::create_dir_all(repo.join(".git")).unwrap();
    write(&repo.join("CLAUDE.md"), 80);
    write(&repo.join("CLAUDE.local.md"), 8);
    write(&repo.join(".claude/rules/b.md"), 4);
    write(&repo.join(".claude/rules/a.md"), 4);
    write(&cwd.join(".claude/CLAUDE.md"), 40);
    write(&dir.path().join("outer/CLAUDE.md"), 20);
    write(&project.join("memory/MEMORY.md"), 12);
    write(&project.join("memory/other.md"), 999);
    let found = inside(dir.path(), memory_files(&config, &cwd, Some(&project)));
    let sized = |path: PathBuf, tokens| SizedFile { path, tokens };
    assert_eq!(
        found,
        [
            sized(config.join("CLAUDE.md"), 100),
            sized(config.join("rules/style.md"), 4),
            sized(project.join("memory/MEMORY.md"), 3),
            sized(cwd.join(".claude/CLAUDE.md"), 10),
            sized(repo.join("CLAUDE.md"), 20),
            sized(repo.join("CLAUDE.local.md"), 2),
            sized(repo.join(".claude/rules/a.md"), 1),
            sized(repo.join(".claude/rules/b.md"), 1),
            sized(dir.path().join("outer/CLAUDE.md"), 5),
        ]
    );
}

#[test]
fn outside_a_repository_the_walk_still_goes_up() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().join("a/b");
    write(&cwd.join("CLAUDE.md"), 8);
    write(&dir.path().join("a/CLAUDE.md"), 8);
    assert_eq!(repo_root(&cwd), None);
    let found = inside(
        dir.path(),
        memory_files(&dir.path().join("none"), &cwd, None),
    );
    let paths: Vec<_> = found.into_iter().map(|file| file.path).collect();
    assert_eq!(
        paths,
        [cwd.join("CLAUDE.md"), dir.path().join("a/CLAUDE.md")]
    );
}

#[test]
fn a_linked_worktree_is_its_own_repository() {
    let dir = tempfile::tempdir().unwrap();
    let worktree = dir.path().join("wt");
    write(&worktree.join(".git"), 10);
    assert_eq!(repo_root(&worktree.join("src")), Some(worktree));
}

#[test]
fn at_most_32_memory_files_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".git")).unwrap();
    let mut cwd = dir.path().to_owned();
    for depth in 0..20 {
        cwd = cwd.join(format!("d{depth}"));
        write(&cwd.join("CLAUDE.md"), 4);
        write(&cwd.join(".claude/CLAUDE.md"), 4);
    }
    let found = memory_files(&dir.path().join("none"), &cwd, None);
    assert_eq!(found.len(), 32);
    assert!(found.iter().all(|file| file.path.starts_with(dir.path())));
}

#[cfg(unix)]
#[test]
fn memory_is_sized_without_being_opened_and_a_link_counts_once() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let cwd = dir.path().join("work");
    fs::create_dir_all(cwd.join(".git")).unwrap();
    write(&config.join("CLAUDE.md"), 400);
    std::os::unix::fs::symlink(config.join("CLAUDE.md"), cwd.join("CLAUDE.md")).unwrap();
    fs::set_permissions(config.join("CLAUDE.md"), fs::Permissions::from_mode(0o000)).unwrap();
    let found = inside(dir.path(), memory_files(&config, &cwd, None));
    fs::set_permissions(config.join("CLAUDE.md"), fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].tokens, 100);
}

#[test]
fn skills_count_by_their_front_matter_from_each_root_once() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("config/skills");
    let project = dir.path().join("repo/.claude/skills");
    fs::create_dir_all(user.join("review")).unwrap();
    fs::write(
        user.join("review/SKILL.md"),
        format!(
            "---\nname: review\ndescription: Reviews a change\n---\n{}",
            "body ".repeat(10_000)
        ),
    )
    .unwrap();
    fs::create_dir_all(project.join("deploy")).unwrap();
    fs::write(
        project.join("deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Ships it\n---\n",
    )
    .unwrap();
    fs::create_dir_all(user.join("not-a-skill")).unwrap();
    let found = skills(&[user.clone(), project, user]);
    assert_eq!(
        found,
        [
            ("review".to_owned(), (6 + 16) / 4),
            ("deploy".to_owned(), (6 + 8) / 4),
        ]
    );
    assert!(skills(&[dir.path().join("none")]).is_empty());
}

#[test]
fn a_rules_folder_is_bounded_and_only_its_markdown_counts() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    for n in 0..100 {
        write(&config.join(format!("rules/r{n:03}.md")), 4);
    }
    fs::create_dir_all(config.join("rules/nested.md")).unwrap();
    let cwd = dir.path().join("w");
    fs::create_dir_all(&cwd).unwrap();
    let found = inside(dir.path(), memory_files(&config, &cwd, None));
    assert!(!found.is_empty() && found.len() <= 32);
    assert!(
        found
            .iter()
            .all(|file| file.path.extension().is_some_and(|ext| ext == "md"))
    );
    assert!(!found.iter().any(|file| file.path.ends_with("nested.md")));
}

#[test]
fn other_files_in_a_rules_folder_do_not_hide_its_rules() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    for n in 0..200 {
        write(&config.join(format!("rules/junk{n:03}.txt")), 4);
    }
    write(&config.join("rules/keep.md"), 8);
    let cwd = dir.path().join("w");
    fs::create_dir_all(&cwd).unwrap();
    let found = inside(dir.path(), memory_files(&config, &cwd, None));
    assert!(
        found
            .iter()
            .any(|file| file.path.ends_with("rules/keep.md"))
    );
}
