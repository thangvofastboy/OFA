//! A review of a checkout other than the focused one, such as an agent
//! task's worktree: opened in the task's workspace, at the scope asked for,
//! its notes going to the agent named or to none.
use super::window;
use crate::browser::{Location, ReviewCheckout, Store};
use crate::review::diff::{Revision, Scope};

fn worktree() -> ReviewCheckout {
    ReviewCheckout {
        repo_key: "/work/repo/.git".into(),
        branch: "task-3".into(),
        checkout: Some("/work/repo-task-3".into()),
    }
}

#[gpui::test]
fn opens_in_the_given_workspace_at_the_scope_with_the_named_agent(cx: &mut gpui::TestAppContext) {
    // The focused workspace `w0` holds an agent in `w0:p1`.
    let (view, cx) = window(cx, Some("idle"));
    let against = Scope::Against(Revision::parse("1a2b3c4").unwrap());
    let id = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_review_for(worktree(), "w1", Some("w0:p1"), against.clone(), window, cx)
        })
    });
    let id = id.unwrap();
    cx.update(|_, cx| {
        let tab = cx.global::<Store>().get(id).unwrap().clone();
        assert_eq!(tab.workspace_id, "w1");
        assert_eq!(tab.origin.as_deref(), Some("w0:p1"));
        assert_eq!(
            tab.location,
            Some(Location::Review {
                checkout: worktree()
            })
        );
        let review = &view.read(cx).reviews[&id];
        assert_eq!(review.scope, against);
        assert_eq!(
            review.agent.as_ref().map(|agent| agent.pane_id.as_str()),
            Some("w0:p1")
        );
    });

    // Asked again, the same tab comes back at the new scope.
    let again = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_review_for(worktree(), "w1", None, Scope::Branch, window, cx)
        })
    });
    assert_eq!(again, Some(id));
    cx.update(|_, cx| assert_eq!(view.read(cx).reviews[&id].scope, Scope::Branch));
}

#[gpui::test]
fn without_an_agent_its_notes_go_to_none_not_the_focused_one(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx, Some("idle"));
    let id = cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_review_for(worktree(), "w1", None, Scope::Branch, window, cx)
        })
    });
    let id = id.unwrap();
    cx.update(|_, cx| {
        assert_eq!(cx.global::<Store>().get(id).unwrap().origin, None);
        assert_eq!(view.read(cx).reviews[&id].agent, None);
    });
}
