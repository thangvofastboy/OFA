//! The Compare and History pickers: typing filters what they list, Enter
//! shows the row picked, and text nothing matches is taken as a revision.
use super::{changes, the, window};
use crate::review::diff::{
    Revision, Scope,
    history::{Commit, Ref, RefKind},
};
use crate::review::view::git_picker::{Kind, Rows, matching};

fn commit(hash: &str, subject: &str) -> Commit {
    Commit {
        hash: hash.repeat(40),
        short: hash.repeat(7),
        author: "Ann".into(),
        time: 0,
        subject: subject.into(),
    }
}

#[test]
fn every_word_must_match_ignoring_case() {
    let texts = ["Fix the parser", "add parser tests", "docs"];
    assert_eq!(matching(texts, "parser"), [0, 1]);
    assert_eq!(matching(texts, "PARSER fix"), [0]);
    assert_eq!(matching(texts, ""), [0, 1, 2]);
    assert!(matching(texts, "nothing").is_empty());
}

#[gpui::test]
fn history_shows_the_commit_picked(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx, None);
    cx.update(|window, cx| view.update(cx, |view, cx| view.seed_review(changes(), window, cx)));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_git_picker(the(view), Kind::History, None, window, cx);
        })
    });
    // The fixture's checkout is not a repository; its listing fails first.
    cx.run_until_parked();
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let picker = view.reviews.values_mut().next().unwrap();
            let picker = picker.git_picker.as_mut().unwrap();
            assert_eq!(picker.kind, Kind::History);
            picker.rows = Rows::Commits(vec![commit("a", "add parser"), commit("b", "fix bug")]);
        })
    });
    cx.simulate_input("fix");
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let review = view.reviews.values().next().unwrap();
            assert!(review.git_picker.is_none());
            assert_eq!(
                review.scope,
                Scope::Commit(Revision::parse(&"b".repeat(40)).unwrap())
            );
        })
    });
}

#[gpui::test]
fn compare_takes_typed_text_as_a_revision(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx, None);
    cx.update(|window, cx| view.update(cx, |view, cx| view.seed_review(changes(), window, cx)));
    let open = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.open_git_picker(the(view), Kind::Compare, None, window, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            view.update(cx, |view, _| {
                let review = view.reviews.values_mut().next().unwrap();
                review.git_picker.as_mut().unwrap().rows = Rows::Refs(vec![Ref {
                    name: "trunk".into(),
                    kind: RefKind::Branch,
                    short: "abc1234".into(),
                    subject: "base".into(),
                }]);
            })
        })
    };
    open(cx);
    // A range is not a revision: the picker stays open.
    cx.simulate_input("a..b");
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let review = view.reviews.values().next().unwrap();
            assert!(review.git_picker.is_some());
            assert_eq!(review.scope, Scope::Uncommitted);
        })
    });
    cx.simulate_keystrokes("escape");
    open(cx);
    cx.simulate_input("HEAD~2");
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let review = view.reviews.values().next().unwrap();
            assert_eq!(
                review.scope,
                Scope::Against(Revision::parse("HEAD~2").unwrap())
            );
        })
    });
}
