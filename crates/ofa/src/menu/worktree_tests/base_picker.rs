use super::*;
use crate::repo_items::{Bases, Commit, Tip};

const OLD: &str = "1111111111111111111111111111111111111111";
const MAIN: &str = "2222222222222222222222222222222222222222";
const CHILD: &str = "3333333333333333333333333333333333333333";

fn tip(name: &str, commit: &str) -> Tip {
    Tip {
        name: name.into(),
        commit: Commit::parse(commit).unwrap(),
    }
}

/// `main` is the main checkout's `HEAD`; the fixture's linked checkout's
/// branch and an older branch follow. Unsearched, the list's rows are `HEAD`,
/// then these in order.
fn bases() -> Bases {
    Bases {
        head: Some(tip("main", MAIN)),
        branches: vec![
            tip("main", MAIN),
            tip("worktree/sidebar-child", CHILD),
            tip("old/work", OLD),
        ],
    }
}

fn open_on(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext, workspace: &str) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let snapshot = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            snapshot.workspaces = sidebar::layout_tests::snapshot(7).workspaces;
            view.live.status = crate::state::ConnectionStatus::Connected;
            view.menu.reset();
            view.open_workspace_menu(workspace, Default::default(), window, cx);
            view.open_workspace_dialog(WorkspaceAction::NewWorktree, window, cx);
        });
    });
    draw(cx);
}

/// `HEAD` keeps the ref the form always sent; a picked branch goes as the
/// full commit it showed, so moving the branch later changes nothing.
#[gpui::test]
fn the_form_sends_head_by_default_and_a_picked_branch_as_its_full_hash(
    cx: &mut gpui::TestAppContext,
) {
    let mut daemon = on_daemon(cx);
    let view = daemon.view.clone();
    for (row, base) in [(0, "HEAD"), (3, OLD)] {
        daemon.cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.menu.reset();
                view.open_workspace_menu("w3", Default::default(), window, cx);
                view.open_workspace_dialog(WorkspaceAction::NewWorktree, window, cx);
                let picker = &mut view.menu.worktree.as_mut().unwrap().base;
                picker.listed(Ok(bases()));
                picker.choose(row);
            })
        });
        daemon.cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                // The last round's creation still waits; only its request matters here.
                view.creations = Default::default();
                view.submit_workspace_dialog(window, cx);
                assert!(view.menu.error.is_none(), "{:?}", view.menu.error);
            })
        });
        assert_eq!(daemon.created_request()["params"]["base"], base);
    }
    daemon.client.handle.disconnect();
}

/// A linked checkout creates through its main checkout, so its `HEAD` row is
/// its own branch, sent by ref as before, until another branch is picked.
#[gpui::test]
fn a_linked_checkout_starts_from_its_own_branch_until_another_is_picked(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(700.)));
    open_on(&view, cx, "w4");
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let picker = &mut view.menu.worktree.as_mut().unwrap().base;
            picker.listed(Ok(bases()));
            assert_eq!(picker.label(), "HEAD (worktree/sidebar-child)");
            assert_eq!(view.form_base(), None);
            let target = view.menu.target.as_ref().unwrap();
            assert_eq!(
                target.base_ref().unwrap(),
                "refs/heads/worktree/sidebar-child"
            );
            view.menu.worktree.as_mut().unwrap().base.choose(1);
            assert_eq!(view.form_base().as_deref(), Some(MAIN));
            assert_eq!(view.form_base_label().as_deref(), Some("main"));
        });
    });
}

/// Opening the row lists `HEAD` and the branches; typing narrows them to
/// branches, Enter picks, and Escape closes the list without the dialog.
#[gpui::test]
fn the_start_from_list_searches_branches_and_picks_with_the_keyboard(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(700.)));
    open_dialog(&view, cx, false, Tab::New);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.menu
                .worktree
                .as_mut()
                .unwrap()
                .base
                .listed(Ok(bases()));
        });
    });
    draw(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).form_base_label().as_deref(),
            Some("HEAD (main)")
        );
    });
    let button = cx.debug_bounds("worktree-base").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("worktree-base-search").is_some());
    assert!(cx.debug_bounds("worktree-base-row-3").is_some());
    cx.simulate_input("old");
    draw(cx);
    assert!(cx.debug_bounds("worktree-base-empty").is_none());
    // `HEAD` steps aside while searching, so the first row is the match.
    assert!(cx.debug_bounds("worktree-base-row-0").is_some());
    assert!(cx.debug_bounds("worktree-base-row-1").is_none());
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert!(cx.debug_bounds("worktree-base-search").is_none());
    let dialog = Some(Page::Dialog(WorkspaceAction::NewWorktree));
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert_eq!(view.form_base().as_deref(), Some(OLD));
        assert_eq!(view.menu.page, dialog);
        // The branch draft never took the search's typing.
        assert!(
            view.menu
                .input
                .as_ref()
                .unwrap()
                .text
                .starts_with("worktree/")
        );
    });
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("worktree-base-search").is_some());
    // A search nothing matches says so rather than leaving a blank list.
    cx.simulate_input("zzz");
    draw(cx);
    assert!(cx.debug_bounds("worktree-base-empty").is_some());
    assert!(cx.debug_bounds("worktree-base-row-0").is_none());
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(cx.debug_bounds("worktree-base-search").is_none());
    cx.update(|_, cx| assert_eq!(view.read(cx).menu.page, dialog));
}

/// Another daemon's repository cannot be read here: the row says so, does
/// not open, and the form keeps creating from `HEAD`.
#[gpui::test]
fn a_base_listing_that_cannot_run_says_why_and_keeps_head(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(700.)));
    open_on(&view, cx, "w3");
    assert!(cx.debug_bounds("worktree-base-note").is_some());
    let button = cx.debug_bounds("worktree-base").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("worktree-base-search").is_none());
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert_eq!(view.form_base(), None);
        assert_eq!(view.form_base_label().as_deref(), Some("HEAD"));
    });
}

/// A reread moves a chosen branch to its new commit; a failed reread keeps
/// the listing already shown.
#[gpui::test]
fn a_reread_follows_the_chosen_branch_and_a_failed_one_keeps_the_list(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    open_on(&view, cx, "w3");
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let picker = &mut view.menu.worktree.as_mut().unwrap().base;
            picker.listed(Ok(bases()));
            picker.choose(1);
            let mut moved = bases();
            moved.branches[0].commit = Commit::parse(OLD).unwrap();
            picker.listed(Ok(moved));
            picker.listed(Err(crate::Error::StaleWorkspace));
            assert_eq!(picker.label(), "main");
            assert_eq!(picker.rows(), 4);
            assert_eq!(view.form_base().as_deref(), Some(OLD));
        });
    });
}
