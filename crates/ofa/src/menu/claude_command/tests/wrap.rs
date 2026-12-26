//! The question shows all of a long Custom command: a word with no space
//! wraps mid-word rather than running out of the panel.
use super::*;

#[gpui::test]
fn a_long_word_wraps_inside_the_question(cx: &mut TestAppContext) {
    let (view, cx, _peer) = window(cx, AgentStatus::Idle);
    cx.simulate_resize(gpui::size(gpui::px(480.), gpui::px(700.)));
    let custom = claude_commands::all()
        .find(|row| row.group == claude_commands::Group::Mods && row.is_custom())
        .unwrap();
    let word = "w".repeat(190);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let prepared = view
                .prepare_claude_command(
                    custom,
                    &[word.as_str()],
                    view.selected_host_id(),
                    Some(PANE),
                )
                .unwrap();
            view.run_claude_command(prepared, window, cx).unwrap();
        })
    });
    view.update(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::ClaudeCommand))
    });
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    let text = cx.debug_bounds("claude-command-text").unwrap();
    let panel = cx.debug_bounds("claude-command").unwrap();
    assert!(text.right() <= panel.right(), "{text:?} in {panel:?}");
    // The panel is as tall as its content: the window clips it, so the
    // button under the text must still be inside the window.
    let send = cx.debug_bounds("claude-command-send").unwrap();
    assert!(text.bottom() <= send.top(), "{text:?} above {send:?}");
    assert!(send.bottom() <= gpui::px(700.), "{send:?} in the window");
    // The menu draws at the UI size and line height, in the terminal face.
    let (font, size, line) = view.update(cx, |view, _| {
        // `text_font` takes the family and fallbacks, not the weight.
        let mut font = view.config.terminal.font();
        font.weight = gpui::FontWeight::default();
        (font, view.config.ui.size, view.config.ui.line_height())
    });
    let shown = format!("/mods {word}");
    let width = cx.update(|window, _| {
        let run = gpui::TextRun {
            len: shown.len(),
            font,
            color: gpui::Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(shown.clone().into(), gpui::px(size), &[run], None)
            .width
    });
    // Inside its 10px padding and the destructive 1px border.
    let inner = text.size.width - gpui::px(22.);
    let lines = (width / inner).ceil();
    assert!(
        lines >= 2.,
        "{width:?} fits {inner:?}: the test proves nothing"
    );
    // Less the 6px padding and 1px border above and below.
    let lines_height = text.size.height - gpui::px(14.);
    assert!(
        lines_height >= gpui::px(lines * line),
        "{lines} lines of {line}px do not fit {text:?}"
    );
}
