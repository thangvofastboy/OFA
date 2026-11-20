use super::*;
use crate::{company::PushScope, policy::glob_matches};
use patterns::{Pattern, exact, patterns};

const BRANCHES: &[&str] = &[
    "a",
    "dev/x/main",
    "feature/a/b",
    "feature/a/c/b",
    "hot-fix",
    "main",
    "main/x",
    "mainx",
    "release",
    "release/1",
    "release/1/2",
    "release/rc/x",
    "release/x",
    "reuse",
    "v1.2",
    "x/main",
    "x/y/z",
];

#[cfg(unix)]
const GLOBS: &[&str] = &[
    "*",
    "**",
    "**/main",
    "**/x/*",
    "?",
    "feature/*/b",
    "feature/**/b",
    "main",
    "re*se",
    "release/*",
    "release/**",
    "release/**/x",
    "v?.?",
];

#[test]
fn single_wildcards_carry_the_slash_count_and_double_ones_none() {
    assert_eq!(
        patterns("release/*"),
        [Pattern {
            slashes: Some(1),
            pattern: "release/*".into(),
        }]
    );
    assert_eq!(
        patterns("release/**/x"),
        [
            Pattern {
                slashes: Some(1),
                pattern: "release/x".into(),
            },
            Pattern {
                slashes: None,
                pattern: "release/*/x".into(),
            },
        ]
    );
    assert_eq!(patterns(" main ")[0].line(), "pattern 0 main");
    assert_eq!(patterns("**")[0].line(), "pattern - *");
}

#[test]
fn globs_no_branch_can_match_give_no_pattern() {
    for glob in ["[ab]", "a\\b", "x y", "a~1", "a^", "a:b", ""] {
        assert!(patterns(glob).is_empty(), "{glob:?}");
        assert!(BRANCHES.iter().all(|branch| !glob_matches(glob, branch)));
    }
}

#[test]
fn only_double_stars_beside_single_wildcards_are_broader() {
    for glob in ["main", "release/*", "release/**", "**/main", "v?.?", "**"] {
        assert!(exact(glob), "{glob}");
    }
    for glob in ["**/x/*", "feature/**/?"] {
        assert!(!exact(glob), "{glob}");
    }
    // Too many `**/` to expand: everything is refused, never less.
    let many = "**/a/**/b/**/c/**/d";
    assert!(!exact(many));
    assert_eq!(patterns(many)[0].pattern, "*");
}

#[test]
fn the_protected_file_starts_with_the_scope() {
    let file = patterns::file(PushScope::Unprotected, &["main".into(), "[x]".into()]);
    let lines: Vec<&str> = file.lines().collect();
    assert!(lines[0].starts_with("# ofa-managed"));
    assert_eq!(lines[1], "scope unprotected");
    assert_eq!(&lines[2..], ["pattern 0 main"]);
}

/// The hook's own fallback, run by `sh` without an `ofa` executable,
/// refuses exactly the branches the policy's glob matches, or a superset
/// where [`exact`] says so.
#[cfg(unix)]
#[test]
fn the_hooks_shell_patterns_match_as_the_policy_does() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join(hook::HOOK), hook::script(None, &dir.join("none"))).unwrap();
    for glob in GLOBS {
        fs::write(
            dir.join(hook::PROTECTED),
            patterns::file(PushScope::Unprotected, &[(*glob).to_owned()]),
        )
        .unwrap();
        for branch in BRANCHES {
            let refused = refused_by_hook(dir, branch);
            let policy = glob_matches(glob, branch);
            if exact(glob) {
                assert_eq!(refused, policy, "{glob} on {branch}");
            } else {
                assert!(refused || !policy, "{glob} lets {branch} through");
            }
        }
    }
}

/// Whether the hook in `dir` refuses a push to `branch`.
#[cfg(unix)]
pub(super) fn refused_by_hook(dir: &Path, branch: &str) -> bool {
    use std::io::Write;
    let mut child = Command::new("sh")
        .arg(dir.join(hook::HOOK))
        .args(["origin", "git@example.com:o/r.git"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let line = format!("refs/heads/work 1111 refs/heads/{branch} 0000\n");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(line.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    !output.status.success()
}
