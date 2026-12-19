// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/repo_items/bases/tests.rs.
// Changes: listed order instead of by name, the cap, no linked or detached checkout reads, no remote create.

use super::*;
use std::path::PathBuf;

const A: &str = "0123456789abcdef0123456789abcdef01234567";
const B: &str = "89abcdef0123456789abcdef0123456789abcdef";

#[test]
fn a_commit_is_a_full_lowercase_object_name() {
    let commit = Commit::parse(&format!("{A}\n")).unwrap();
    assert_eq!(commit.as_str(), A);
    assert_eq!(commit.short(), "0123456");
    assert!(Commit::parse(&"a".repeat(64)).is_some());
    for refused in [
        "0123456",
        "refs/heads/main",
        &A.to_uppercase(),
        &format!("{A}0"),
        &A.replace('0', "g"),
        "",
    ] {
        assert_eq!(Commit::parse(refused), None, "{refused}");
    }
}

#[test]
fn every_branch_is_offered_in_listed_order_and_head_is_marked() {
    let output = [
        format!(" \0refs/heads/zeta\0{A}"),
        format!("*\0refs/heads/main\0{B}"),
        format!(" \0refs/heads/Alpha\0{A}"),
        format!(" \0refs/heads/-hostile\0{A}"),
        " \0refs/heads/short\0abcdef1".to_owned(),
        format!(" \0refs/remotes/origin/main\0{A}"),
        "not a ref line".to_owned(),
    ]
    .join("\n");
    let bases = parse(&output);
    let names: Vec<_> = bases.branches.iter().map(|tip| tip.name.as_str()).collect();
    assert_eq!(names, ["zeta", "main", "Alpha"]);
    let head = bases.head.unwrap();
    assert_eq!((head.name.as_str(), head.commit.as_str()), ("main", B));
}

#[test]
fn a_detached_head_names_no_branch() {
    let bases = parse(&format!(" \0refs/heads/main\0{A}"));
    assert_eq!(bases.head, None);
}

#[test]
fn the_cap_drops_the_oldest_branches_but_never_heads_branch() {
    let mut lines: Vec<String> = (0..LIMIT + 20)
        .map(|index| format!(" \0refs/heads/b{index}\0{A}"))
        .collect();
    lines.push(format!("*\0refs/heads/old-main\0{B}"));
    let bases = parse(&lines.join("\n"));
    assert_eq!(bases.branches.len(), LIMIT);
    assert_eq!(bases.branches[0].name, "b0");
    assert_eq!(bases.head.map(|tip| tip.name).as_deref(), Some("old-main"));
}

#[test]
fn a_search_matches_the_name_or_the_start_of_the_hash() {
    let tip = Tip {
        name: "Feature/Login".into(),
        commit: Commit::parse(A).unwrap(),
    };
    assert!(tip.matches("login"));
    assert!(tip.matches("01234"));
    assert!(!tip.matches("cdef"));
}

struct Repo {
    _temporary: tempfile::TempDir,
    config: PathBuf,
    main: PathBuf,
}

impl Repo {
    /// `main` checked out, `feature` checked out in a linked checkout at a
    /// newer commit, and `idle` without a checkout.
    fn new() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        // A regular empty file works with Git on Windows ARM64, unlike NUL.
        let config = temporary.path().join("gitconfig");
        std::fs::write(&config, "").unwrap();
        let linked = temporary.path().join("linked");
        let repo = Self {
            config,
            main: temporary.path().join("repo"),
            _temporary: temporary,
        };
        std::fs::create_dir_all(&repo.main).unwrap();
        repo.git(&repo.main, &["init", "--initial-branch=main"]);
        repo.git(&repo.main, &["commit", "--allow-empty", "--message=one"]);
        repo.git(&repo.main, &["branch", "idle"]);
        let path = linked.to_string_lossy().into_owned();
        repo.git(&repo.main, &["worktree", "add", "-b", "feature", &path]);
        repo.git(&linked, &["commit", "--allow-empty", "--message=two"]);
        repo
    }

    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .env("GIT_CONFIG_GLOBAL", &self.config)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "core.fsmonitor=false", "-c", "commit.gpgsign=false"])
            .args(["-c", "user.email=test@example.invalid"])
            .args(["-c", "user.name=Test", "-C"])
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn commit(&self, name: &str) -> String {
        self.git(&self.main, &["rev-parse", name])
    }
}

/// Against a real repository: branches with and without a checkout are all
/// offered, each with its full commit, and `HEAD` is the main checkout's.
#[test]
fn a_real_repository_offers_every_branch_with_its_commit() {
    let repo = Repo::new();
    let input = Input {
        checkout: None,
        repo_key: Some(repo.main.join(".git").to_string_lossy().into_owned()),
        branch: "main".into(),
    };
    let bases = list(&input, &|| false).unwrap();
    // Commits made in the same second tie on date, so order is not asserted.
    let mut tips: Vec<_> = bases
        .branches
        .iter()
        .map(|tip| (tip.name.clone(), tip.commit.as_str().to_owned()))
        .collect();
    tips.sort();
    let expected: Vec<_> = ["feature", "idle", "main"]
        .into_iter()
        .map(|name| (name.to_owned(), repo.commit(name)))
        .collect();
    assert_eq!(tips, expected);
    let head = bases.head.unwrap();
    assert_eq!(
        (head.name.as_str(), head.commit.as_str()),
        ("main", repo.commit("main").as_str())
    );
}

#[test]
fn a_relative_repository_is_refused_before_git_runs() {
    let input = Input {
        checkout: None,
        repo_key: Some("relative/.git".into()),
        branch: "main".into(),
    };
    assert!(matches!(
        list(&input, &|| false),
        Err(Error::PrAbsolutePath)
    ));
}
