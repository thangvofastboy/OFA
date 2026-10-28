//! What a code tab's status bar says of its editor: where the caret is,
//! what is selected, how the file is indented and ends its lines, its
//! language, whether a language server speaks it, and the view's zoom and
//! wrap. Read from the editor's state as it is; nothing here is worked out
//! while drawing that is not already known.
use super::CodeEditor;

/// The editor's state, as the status bar shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Status {
    /// 1-based.
    pub(crate) line: usize,
    pub(crate) column: usize,
    /// Characters selected, and carets besides the first.
    pub(crate) selected: usize,
    pub(crate) carets: usize,
    pub(crate) indent: (usize, bool),
    pub(crate) crlf: bool,
    pub(crate) language: Option<&'static str>,
    pub(crate) served: bool,
    pub(crate) wrap: bool,
    /// Points the text is zoomed by.
    pub(crate) zoom: f32,
}

impl CodeEditor {
    pub(crate) fn status(&self) -> Status {
        let buffer = &self.buffer;
        let row = buffer.row_of(buffer.cursor);
        let start = buffer.line_range(row).start;
        Status {
            line: row + 1,
            column: buffer.text()[start..buffer.cursor].chars().count() + 1,
            selected: buffer.selected().chars().count(),
            carets: buffer.other_carets().count(),
            indent: buffer.indent_style(),
            crlf: buffer.ending == crate::code_view::buffer::Ending::CrLf,
            language: self.language,
            served: self.assist.served,
            wrap: self.wrap,
            zoom: self.zoom,
        }
    }

    /// Switches this tab's word wrap, as Alt-Z does.
    pub(crate) fn toggle_wrap(&mut self, cx: &mut gpui::Context<Self>) {
        self.wrap = !self.wrap;
        self.scroll.x = gpui::px(0.);
        cx.notify();
    }
}
