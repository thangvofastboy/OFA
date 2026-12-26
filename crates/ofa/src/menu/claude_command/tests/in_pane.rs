//! A command that opens a board in Claude's pane says so before it is
//! typed, in its form and in the palette.
use super::*;

fn form_says_in_pane(id: &str, cx: &mut TestAppContext) -> bool {
    let (view, cx, _peer) = window(cx, AgentStatus::Idle);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_claude_form(row(id), Some(PANE.to_owned()), window, cx)
        })
    });
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    cx.debug_bounds("claude-form-in-pane").is_some()
}

#[gpui::test]
fn a_form_for_a_board_says_it_opens_in_the_pane(cx: &mut TestAppContext) {
    assert!(row("mods.todo_add").opens_in_pane());
    assert!(form_says_in_pane("mods.todo_add", cx));
}

#[gpui::test]
fn a_form_answered_in_the_transcript_says_nothing_of_the_pane(cx: &mut TestAppContext) {
    assert!(!row("profile.auto_threshold").opens_in_pane());
    assert!(!form_says_in_pane("profile.auto_threshold", cx));
}

#[gpui::test]
fn the_question_for_a_board_says_it_opens_in_the_pane(cx: &mut TestAppContext) {
    let (view, cx, _peer) = window(cx, AgentStatus::Idle);
    for (id, in_pane) in [("mods.todo_add", true), ("mods.rule_add", false)] {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                let prepared = view
                    .prepare_claude_command(row(id), &["x"], view.selected_host_id(), Some(PANE))
                    .unwrap();
                assert_eq!(prepared.opens_in_pane, in_pane, "{id}");
                view.run_claude_command(prepared, window, cx).unwrap();
            })
        });
        view.update(cx, |view, _| {
            assert_eq!(view.menu.page, Some(Page::ClaudeCommand))
        });
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
        assert_eq!(
            cx.debug_bounds("claude-command-in-pane").is_some(),
            in_pane,
            "{id}"
        );
    }
}
