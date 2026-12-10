use super::*;
use crate::menu::pr_queue::PrChange;

fn queueable() -> crate::pull_request::PullRequest {
    let mut pr = crate::pull_request::fixture().unwrap();
    pr.merge_queue = true;
    pr
}

#[gpui::test]
fn a_command_opens_the_merge_dialog_which_only_a_click_confirms(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, crate::pull_request::fixture().unwrap());
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let change = PrChange::Merge(Some(MergeMethod::Rebase));
            assert!(!view.ask_pr_change(change, window, cx), "a menu is open");
            view.dismiss_menu(window, cx);
            assert!(view.ask_pr_change(change, window, cx));
            assert_eq!(view.menu.page, Some(Page::PrMerge));
            assert_eq!(view.menu.merge_method, Some(MergeMethod::Rebase));
            assert!(view.pr_actions.running().is_none());
        })
    });
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert!(view.pr_actions.running().is_none(), "Enter never confirms");
        assert_eq!(view.menu.page, Some(Page::PrMerge));
    });
    draw(cx);
    let confirm = cx.debug_bounds("pr-merge-confirm").unwrap();
    cx.simulate_click(confirm.center(), Default::default());
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).pr_actions.running(),
            Some(&Action::Merge(MergeMethod::Rebase))
        );
    });
}

#[gpui::test]
fn the_merge_queue_confirmation_sends_nothing_until_clicked(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, queueable());
    cx.update(|_, cx| {
        assert!(labels(view.read(cx)).contains(&"Add to merge queue...".to_owned()));
    });
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.dismiss_menu(window, cx);
            assert!(view.ask_pr_change(PrChange::Queue, window, cx));
            assert_eq!(view.menu.page, Some(Page::PrQueue));
        })
    });
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| assert!(view.read(cx).pr_actions.running().is_none()));
    draw(cx);
    let confirm = cx.debug_bounds("pr-queue-confirm").unwrap();
    cx.simulate_click(confirm.center(), Default::default());
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert_eq!(view.pr_actions.running(), Some(&Action::Queue));
        assert_eq!(view.menu.page, Some(Page::Git));
    });
}

#[gpui::test]
fn a_base_branch_without_a_queue_is_neither_offered_nor_queued(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, crate::pull_request::fixture().unwrap());
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            assert!(!labels(view).contains(&"Add to merge queue...".to_owned()));
            view.open_pr_queue();
            view.submit_pr_queue(cx);
            assert!(view.pr_actions.running().is_none());
            assert_eq!(view.menu.page, Some(Page::PrQueue));
            assert_eq!(
                view.menu.error.as_deref(),
                Some("not queued: the base branch has no merge queue")
            );
        })
    });
}
