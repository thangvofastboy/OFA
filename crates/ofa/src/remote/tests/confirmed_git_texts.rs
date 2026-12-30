//! What a Git or pull request confirm says: the repository it acts on, and
//! the body it will post, cut visibly rather than silently. A failure while
//! running is told apart from a changed target.
use crate::{
    cli::control::PrReviewKind,
    pr_actions::Target,
    pull_request::fixture,
    remote::confirmed::{Unconfirmable, git},
};

fn target() -> Target {
    Target::try_from(&fixture().unwrap()).unwrap()
}

#[test]
fn pull_request_confirms_name_the_repository() {
    let target = target();
    for text in [
        git::resolve_pr_queue(&target).text,
        git::resolve_pr_comment(&target, "LGTM".into()).text,
        git::resolve_pr_review(&target, PrReviewKind::Approve, String::new()).text,
    ] {
        assert!(text.contains("example/project#8"), "{text}");
    }
}

#[test]
fn a_long_body_is_shown_cut_with_an_ellipsis_and_posted_whole() {
    let target = target();
    let body = format!("{} END", "word ".repeat(100));
    let resolved = git::resolve_pr_comment(&target, body.clone());
    assert!(resolved.text.ends_with("…\""), "{}", resolved.text);
    assert!(!resolved.text.contains("END"));
    let crate::remote::confirmed::Confirmed::PrComment(comment) = resolved.target else {
        panic!("expected a comment target");
    };
    assert_eq!(comment.body, body);

    let review = git::resolve_pr_review(&target, PrReviewKind::Changes, body).text;
    assert!(review.ends_with("…\""), "{review}");
    let short =
        git::resolve_pr_review(&target, PrReviewKind::Comment, "Fix \u{202E}this".into()).text;
    assert!(short.ends_with(": \"Fix  this\""), "{short}");
}

#[cfg(unix)]
fn git_in(dir: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

#[cfg(unix)]
fn checkout(name: &str) -> (tempfile::TempDir, crate::pull_request::Input) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join(name);
    std::fs::create_dir(&root).unwrap();
    git_in(&root, &["init", "-q", "-b", "feat/x"]);
    std::fs::write(root.join("a.txt"), "1\n").unwrap();
    git_in(&root, &["add", "a.txt"]);
    git_in(&root, &["commit", "-q", "-m", "first"]);
    let input = crate::pull_request::Input {
        repo_key: Some(root.join(".git").to_string_lossy().into_owned()),
        checkout: Some(root.to_string_lossy().into_owned()),
        branch: "feat/x".to_owned(),
    };
    (dir, input)
}

#[cfg(unix)]
#[test]
fn push_and_create_confirms_name_the_checkout() {
    let (_dir, input) = checkout("shop-api");
    assert!(git::resolve_push(&input).unwrap().text.contains("shop-api"));
    let created = git::resolve_pr_create(&input, Some("Add it".into()), "Details".into())
        .unwrap()
        .text;
    assert!(created.contains("shop-api"), "{created}");
    assert!(created.contains("\"Add it\""), "{created}");
    assert!(created.ends_with(": \"Details\""), "{created}");
}

#[cfg(unix)]
#[test]
fn a_push_that_fails_is_a_failure_not_a_changed_target() {
    // No `origin`: the push fails though nothing about the target changed.
    let (_dir, input) = checkout("no-origin");
    let crate::remote::confirmed::Confirmed::Push(target) =
        git::resolve_push(&input).unwrap().target
    else {
        panic!("expected a push target");
    };
    assert_eq!(git::run_push(&target, "Phone"), Err(Unconfirmable::Failed));
}
