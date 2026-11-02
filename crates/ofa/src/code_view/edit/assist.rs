//! What a language server adds to the editor: its diagnostics drawn under
//! the text, a completion list at the caret, and the keys that ask for a
//! definition, completions, or formatting. The editor only asks, through
//! [`LspAsk`]; the window talks to the server and hands results back.
use super::CodeEditor;
use crate::{
    i18n::tr,
    lsp::{Completion, Diagnostic, Severity},
};
use gpui::{prelude::*, *};
use std::time::Duration;

/// Rows of the completion list shown at once.
const SHOWN: usize = 8;
/// Letters typed in a word before completions are asked for unprompted.
const WORD_TRIGGER: usize = 2;
/// How long typing pauses before an automatic save.
pub(super) const AUTO_SAVE: Duration = Duration::from_millis(1_000);

/// What the editor asks the window to get from its language server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LspAsk {
    Definition {
        offset: usize,
    },
    Complete {
        offset: usize,
    },
    /// Formats the file, then saves it with `save`.
    Format {
        save: bool,
    },
    /// The documentation of the word at `offset`.
    Hover {
        offset: usize,
    },
    /// Every place the symbol at `offset` is used.
    References {
        offset: usize,
    },
    /// A new name for the symbol at `offset`, asked of the user first.
    Rename {
        offset: usize,
    },
    /// The signature of the call the caret is in.
    Signature {
        offset: usize,
    },
    /// The code actions for the selection `start..end`.
    CodeActions {
        start: usize,
        end: usize,
    },
    /// The user picked code action `index` of those last offered.
    ChooseAction {
        index: usize,
    },
}

impl EventEmitter<LspAsk> for CodeEditor {}

/// The completion list open at the caret.
struct Popup {
    items: Vec<Completion>,
    /// Where the word being completed starts.
    start: usize,
    selected: usize,
}

/// The editor's language-server state, set by the window.
#[derive(Default)]
pub(crate) struct Assist {
    pub(crate) diagnostics: Vec<Diagnostic>,
    popup: Option<Popup>,
    /// A server speaks this file: the keys ask only then.
    pub(crate) served: bool,
    /// That server formats files.
    pub(crate) formats: bool,
    /// Characters the server completes after, such as `.`.
    pub(crate) triggers: Vec<String>,
    pub(crate) format_on_save: bool,
    pub(crate) auto_save: bool,
    /// Brackets and quotes are typed in pairs.
    pub(crate) auto_close: bool,
    /// The automatic save waiting for typing to pause.
    pub(super) saving_soon: Option<Task<()>>,
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

impl CodeEditor {
    /// Where the word ending at `offset` starts.
    fn word_start(&self, offset: usize) -> usize {
        let text = &self.buffer.text()[..offset.min(self.buffer.text().len())];
        text.char_indices()
            .rev()
            .take_while(|(_, ch)| is_word(*ch))
            .last()
            .map_or(offset, |(at, _)| at)
    }

    /// The completions that still match what was typed since the list
    /// opened, by their filter text, ignoring case.
    fn matching(&self) -> Vec<&Completion> {
        let Some(popup) = &self.assist.popup else {
            return Vec::new();
        };
        let cursor = self.buffer.cursor;
        let typed = self
            .buffer
            .text()
            .get(popup.start.min(cursor)..cursor)
            .unwrap_or_default()
            .to_lowercase();
        popup
            .items
            .iter()
            .filter(|item| item.filter.to_lowercase().starts_with(&typed))
            .collect()
    }

    /// Text came in from the keyboard or the input method: the list
    /// narrows, closes, or opens.
    pub(super) fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        if !self.assist.served || self.buffer.marked.is_some() {
            return;
        }
        let cursor = self.buffer.cursor;
        if let Some(popup) = &self.assist.popup {
            if cursor < popup.start || !text.chars().all(is_word) || self.matching().is_empty() {
                self.assist.popup = None;
            } else {
                return;
            }
        }
        let trigger = self
            .assist
            .triggers
            .iter()
            .any(|trigger| text.ends_with(trigger.as_str()));
        let word = self.buffer.text()[self.word_start(cursor)..cursor]
            .chars()
            .count();
        if trigger || (text.chars().all(is_word) && word == WORD_TRIGGER) {
            cx.emit(LspAsk::Complete { offset: cursor });
        }
    }

    /// The server's completions for the caret at `offset`, if the caret has
    /// not left that word since.
    pub(crate) fn show_completions(
        &mut self,
        items: Vec<Completion>,
        offset: usize,
        cx: &mut Context<Self>,
    ) {
        let start = self.word_start(offset);
        let cursor = self.buffer.cursor;
        if items.is_empty() || cursor < start || self.word_start(cursor) != start {
            self.assist.popup = None;
            return;
        }
        self.assist.popup = Some(Popup {
            items,
            start,
            selected: 0,
        });
        if self.matching().is_empty() {
            self.assist.popup = None;
        }
        cx.notify();
    }

    pub(crate) fn completing(&self) -> bool {
        self.assist.popup.is_some()
    }

    pub(super) fn close_completions(&mut self) {
        self.assist.popup = None;
    }

    /// A backspace keeps the list while the caret stays in its word.
    pub(super) fn backspaced(&mut self) {
        let cursor = self.buffer.cursor;
        if self
            .assist
            .popup
            .as_ref()
            .is_some_and(|popup| cursor < popup.start)
            || self.matching().is_empty()
        {
            self.assist.popup = None;
        }
    }

    /// Takes the selected completion in place of the word typed.
    fn accept(&mut self, cx: &mut Context<Self>) {
        let chosen = {
            let matching = self.matching();
            let Some(popup) = &self.assist.popup else {
                return;
            };
            matching.get(popup.selected).map(|item| (*item).clone())
        };
        let start = self.assist.popup.as_ref().map_or(0, |popup| popup.start);
        self.assist.popup = None;
        let Some(item) = chosen else {
            return;
        };
        let from = item.range.map_or(start, |range| range.start.min(start));
        self.buffer.replace(from..self.buffer.cursor, &item.text);
        self.edited(cx);
    }

    /// Up, Down, Enter, Tab and Escape while the list is open; whether the
    /// key was the list's.
    pub(super) fn popup_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let count = self.matching().len();
        let Some(popup) = self.assist.popup.as_mut() else {
            return false;
        };
        match key {
            "up" => popup.selected = (popup.selected + count - 1) % count.max(1),
            "down" => popup.selected = (popup.selected + 1) % count.max(1),
            "enter" | "tab" => self.accept(cx),
            "escape" => self.assist.popup = None,
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The server's diagnostics for the text, worst first.
    pub(crate) fn set_diagnostics(&mut self, diagnostics: Vec<Diagnostic>, cx: &mut Context<Self>) {
        if self.assist.diagnostics != diagnostics {
            self.assist.diagnostics = diagnostics;
            cx.notify();
        }
    }

    pub(crate) fn diagnostics(&self) -> &[Diagnostic] {
        &self.assist.diagnostics
    }

    /// A rename's or a code action's edits, placed in this text, as one
    /// step of the undo history.
    pub(crate) fn apply_edits(
        &mut self,
        edits: &[(std::ops::Range<usize>, String)],
        cx: &mut Context<Self>,
    ) {
        if self.buffer.apply_edits(edits) {
            self.edited(cx);
        }
    }

    /// The edits a format returned, unless the text moved on since it was
    /// asked; then the save that waited on them.
    pub(crate) fn apply_format(
        &mut self,
        edits: &[(std::ops::Range<usize>, String)],
        revision: Option<u64>,
        save: bool,
        cx: &mut Context<Self>,
    ) {
        if revision == Some(self.buffer.revision) && self.buffer.apply_edits(edits) {
            self.edited(cx);
        }
        if save {
            self.save(cx);
        }
    }

    /// Saves, formatting first when the server formats and the setting
    /// says to; the window saves once the edits land, or without them.
    pub(super) fn save_or_format(&mut self, cx: &mut Context<Self>) {
        if self.assist.format_on_save && self.assist.formats {
            cx.emit(LspAsk::Format { save: true });
        } else {
            self.save(cx);
        }
    }

    /// After an edit: an automatic save once typing pauses, when on. It
    /// saves as typed, never formatting, so the text does not move under
    /// the caret.
    pub(super) fn schedule_auto_save(&mut self, cx: &mut Context<Self>) {
        if !self.assist.auto_save {
            self.assist.saving_soon = None;
            return;
        }
        let revision = self.buffer.revision;
        self.assist.saving_soon = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTO_SAVE).await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.buffer.revision == revision && !this.conflict;
                if settled && this.is_dirty() && !this.is_saving() {
                    this.save(cx);
                }
            });
        }));
    }

    /// The colour a diagnostic of `severity` is drawn in.
    pub(super) fn severity_colour(&self, severity: Severity) -> Hsla {
        let theme = &self.theme;
        let slot = match severity {
            Severity::Error => 1,
            Severity::Warning => 3,
            Severity::Information | Severity::Hint => 4,
        };
        rgb(theme.ink(theme.palette[slot])).into()
    }

    /// The message of the worst diagnostic under the caret, as a strip
    /// under the text.
    pub(super) fn render_diagnostic(&self) -> Option<Div> {
        let cursor = self.buffer.cursor;
        let row = self.buffer.row_of(cursor);
        let here = self
            .assist
            .diagnostics
            .iter()
            .find(|found| found.range.start <= cursor && cursor <= found.range.end)
            .or_else(|| {
                self.assist
                    .diagnostics
                    .iter()
                    .find(|found| self.buffer.row_of(found.range.start) == row)
            })?;
        Some(
            div()
                .debug_selector(|| "code-diagnostic".into())
                .flex_none()
                .px(px(10.))
                .py(px(4.))
                .border_t_1()
                .border_color(rgb(self.theme.active))
                .bg(rgb(self.theme.surface))
                .text_color(self.severity_colour(here.severity))
                .child(here.message.clone()),
        )
    }

    /// The completion list, drawn over the text under the word.
    pub(super) fn render_completions(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let popup = self.assist.popup.as_ref()?;
        let at = self.point_of(popup.start)?;
        let matching = self.matching();
        let theme = &self.theme;
        let first = popup.selected.saturating_sub(SHOWN - 1);
        let rows: Vec<Stateful<Div>> = matching
            .iter()
            .enumerate()
            .skip(first)
            .take(SHOWN)
            .map(|(index, item)| {
                div()
                    .id(("code-completion", index))
                    .debug_selector(move || format!("code-completion-{index}"))
                    .px(px(8.))
                    .py(px(2.))
                    .flex()
                    .gap(px(12.))
                    .rounded(px(crate::config::corners::small()))
                    .cursor_pointer()
                    .when(index == popup.selected, |row| row.bg(rgb(theme.active)))
                    .child(div().flex_none().child(item.label.clone()))
                    .children(item.detail.clone().map(|detail| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(theme.muted))
                            .child(detail)
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(popup) = this.assist.popup.as_mut() {
                                popup.selected = index;
                            }
                            this.accept(cx);
                        }),
                    )
            })
            .collect();
        let below = at + point(px(0.), self.painted.line_height);
        Some(deferred(
            anchored().position(below).child(
                div()
                    .debug_selector(|| "code-completions".into())
                    .min_w(px(220.))
                    .max_w(px(520.))
                    .p(px(3.))
                    .flex()
                    .flex_col()
                    .rounded(px(crate::config::corners::control()))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgb(theme.surface))
                    .text_color(rgb(theme.foreground))
                    .shadow_lg()
                    .children(rows),
            ),
        ))
    }

    /// A short count for the tab's header, such as "2 errors, 1 warning".
    pub(crate) fn diagnostic_summary(&self) -> Option<String> {
        let errors = self
            .assist
            .diagnostics
            .iter()
            .filter(|found| found.severity == Severity::Error)
            .count();
        let warnings = self
            .assist
            .diagnostics
            .iter()
            .filter(|found| found.severity == Severity::Warning)
            .count();
        let errors = match errors {
            0 => None,
            1 => Some(tr("1 error").to_owned()),
            count => Some(crate::i18n::trf("{} errors", &[&count])),
        };
        let warnings = match warnings {
            0 => None,
            1 => Some(tr("1 warning").to_owned()),
            count => Some(crate::i18n::trf("{} warnings", &[&count])),
        };
        let parts: Vec<String> = [errors, warnings].into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}
