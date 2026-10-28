//! Blame in the review: each line names the commit it came from, removed
//! lines in the revision the diff starts from, and a click follows it back.
use super::{the, window};
use crate::pull_request::Input;
use crate::review::diff::{Kind, Revision, Scope, load};
use std::process::Command;

/// A repository where `lib.rs` was made by Ann in "base", then line two
/// changed by Bob in "change two". Returns it and its input.
fn repository() -> (tempfile::TempDir, Input) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_str().unwrap().to_owned();
    let git = |author: &str, args: &[&str]| {
        let output = Command::new("git")
            .args(["-C", &path, "-c", &format!("user.name={author}")])
            .args([
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(["-c", "core.hooksPath=/dev/null"])
            .args(args)
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    };
    let file = directory.path().join("lib.rs");
    git("Ann", &["init", "-q", "-b", "main"]);
    std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
    git("Ann", &["add", "-A"]);
    git("Ann", &["commit", "-qm", "base"]);
    std::fs::write(&file, "one\ntwo changed\nthree\n").unwrap();
    git("Bob", &["commit", "-qam", "change two"]);
    let checkout = directory.path().canonicalize().unwrap();
    let input = Input {
        checkout: Some(checkout.to_str().unwrap().to_owned()),
        repo_key: Some(checkout.join(".git").to_str().unwrap().to_owned()),
        branch: "main".into(),
    };
    (directory, input)
}

#[gpui::test]
fn each_line_names_its_commit_and_a_click_follows_it(cx: &mut gpui::TestAppContext) {
    let (_directory, input) = repository();
    let mut loaded = load(
        &input,
        Scope::Commit(Revision::parse("HEAD").unwrap()),
        None,
        false,
    )
    .unwrap();
    loaded.read_all();
    let lines = loaded.diff.files[0].lines().unwrap().clone();
    let find = |kind: Kind| {
        (0..lines.len())
            .find(|&index| lines.get(index).unwrap().kind == kind)
            .unwrap()
    };
    let (removed, added, context) = (find(Kind::Removed), find(Kind::Added), find(Kind::Context));
    let (view, cx) = window(cx, None);
    cx.update(|window, cx| view.update(cx, |view, cx| view.seed_review(loaded, window, cx)));
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let id = the(view);
            view.toggle_review_blame(id, cx);
            for line in [removed, added, context] {
                view.want_review_blame(id, 0, line, cx);
            }
        })
    });
    cx.run_until_parked();
    let commit = |line: usize, cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |view, _| {
            let review = view.reviews.values().next().unwrap();
            let commit = review.line_commit(0, line).unwrap();
            (
                commit.author.clone(),
                commit.summary.clone(),
                commit.hash.clone(),
            )
        })
    };
    // The removed line came from the parent; the added one is this commit.
    let (author, summary, base) = commit(removed, cx);
    assert_eq!((author.as_str(), summary.as_str()), ("Ann", "base"));
    assert_eq!(commit(added, cx).1, "change two");
    assert_eq!(commit(context, cx).1, "base");

    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    let selector: &'static str = format!("review-blame-0-{removed}").leak();
    let label = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(label.center(), gpui::Modifiers::default());
    view.read_with(cx, |view, _| {
        let review = view.reviews.values().next().unwrap();
        assert_eq!(review.scope, Scope::Commit(Revision::parse(&base).unwrap()));
    });
}
