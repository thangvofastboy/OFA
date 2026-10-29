//! The language server's richer help in the editor: a card with a symbol's
//! documentation when the pointer rests on it, the signature of the call
//! being typed above the caret, and the code actions offered at the caret
//! as a list to pick from. The editor asks through [`LspAsk`]; the window
//! talks to the server and hands the answers back here.
use super::{CodeEditor, LspAsk};
use crate::lsp::Signature;
use gpui::{prelude::*, *};
use std::time::Duration;

/// How long the pointer rests on a word before its documentation is asked.
const HOVER_DELAY: Duration = Duration::from_millis(500);
const CARD_WIDTH: f32 = 480.;
/// Code actions shown at once.
const SHOWN: usize = 10;

/// The pointer resting on the text.
pub(super) struct Resting {
    offset: usize,
    position: Point<Pixels>,
    /// The documentation, once it came.
    text: Option<String>,
    _wait: Task<()>,
}

/// The code actions offered at the caret.
pub(super) struct Actions {
    titles: Vec<String>,
    selected: usize,
}

/// What the server shows beside the text.
#[derive(Default)]
pub(crate) struct Help {
    resting: Option<Resting>,
    signature: Option<Signature>,
    actions: Option<Actions>,
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

impl CodeEditor {
    /// The pointer moved over the text at `position`: a rest on a word asks
    /// for its documentation once the pause is over.
    pub(super) fn rest_on_text(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.assist.served || self.blame_hover.is_some() {
            return self.leave_text(cx);
        }
        let inside = self
            .painted
            .bounds
            .is_some_and(|bounds| bounds.contains(&position));
        let offset = self.offset_at(position);
        let on_word = self.buffer.text()[offset..]
            .chars()
            .next()
            .is_some_and(is_word);
        if !inside || !on_word {
            return self.leave_text(cx);
        }
        let start = self.word_around(offset);
        if self
            .help
            .resting
            .as_ref()
            .is_some_and(|resting| resting.offset == start)
        {
            return;
        }
        let wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            let _ = this.update(cx, |_, cx| cx.emit(LspAsk::Hover { offset: start }));
        });
        self.help.resting = Some(Resting {
            offset: start,
            position,
            text: None,
            _wait: wait,
        });
        cx.notify();
    }

    /// Where the word holding `offset` starts.
    fn word_around(&self, offset: usize) -> usize {
        self.buffer.text()[..offset]
            .char_indices()
            .rev()
            .take_while(|(_, ch)| is_word(*ch))
            .last()
            .map_or(offset, |(at, _)| at)
    }

    pub(super) fn leave_text(&mut self, cx: &mut Context<Self>) {
        if self.help.resting.take().is_some() {
            cx.notify();
        }
    }

    /// The documentation the server gave for the word at `offset`, if the
    /// pointer still rests there.
    pub(crate) fn show_hover(
        &mut self,
        offset: usize,
        text: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(resting) = &mut self.help.resting
            && resting.offset == offset
        {
            resting.text = text;
            cx.notify();
        }
    }

    /// The signature of the call being typed, or none to close it.
    pub(crate) fn show_signature(&mut self, signature: Option<Signature>, cx: &mut Context<Self>) {
        self.help.signature = signature;
        cx.notify();
    }

    /// After typing: an opening bracket or a comma asks for the signature,
    /// a closing one ends it.
    pub(super) fn signature_typed(&mut self, text: &str, cx: &mut Context<Self>) {
        if !self.assist.served {
            return;
        }
        if text.ends_with(['(', ',']) {
            cx.emit(LspAsk::Signature {
                offset: self.buffer.cursor,
            });
        } else if text.ends_with(')') && self.help.signature.is_some() {
            self.show_signature(None, cx);
        }
    }

    #[cfg(test)]
    pub(crate) fn hover_text(&self) -> Option<String> {
        self.help.resting.as_ref()?.text.clone()
    }

    #[cfg(test)]
    pub(crate) fn signature(&self) -> Option<&Signature> {
        self.help.signature.as_ref()
    }

    /// The titles of the code actions offered, to pick one.
    pub(crate) fn show_actions(&mut self, titles: Vec<String>, cx: &mut Context<Self>) {
        self.help.actions = (!titles.is_empty()).then_some(Actions {
            titles,
            selected: 0,
        });
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn choosing_action(&self) -> bool {
        self.help.actions.is_some()
    }

    /// Up, Down, Enter and Escape while actions are offered, or Escape
    /// while a signature shows; whether the key was theirs.
    pub(super) fn help_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if let Some(actions) = self.help.actions.as_mut() {
            let count = actions.titles.len().max(1);
            match key {
                "up" => actions.selected = (actions.selected + count - 1) % count,
                "down" => actions.selected = (actions.selected + 1) % count,
                "enter" => {
                    let index = actions.selected;
                    self.help.actions = None;
                    cx.emit(LspAsk::ChooseAction { index });
                }
                "escape" => self.help.actions = None,
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if key == "escape" && self.help.signature.is_some() {
            self.show_signature(None, cx);
            return true;
        }
        false
    }

    /// The documentation card at the pointer, once it came.
    pub(super) fn render_hover(&self) -> Option<impl IntoElement> {
        let resting = self.help.resting.as_ref()?;
        let text = resting.text.clone()?;
        let theme = &self.theme;
        Some(deferred(
            anchored()
                .position(resting.position + point(px(8.), px(18.)))
                .snap_to_window()
                .child(
                    div()
                        .debug_selector(|| "code-hover".into())
                        .w(px(CARD_WIDTH))
                        .max_h(px(360.))
                        .overflow_hidden()
                        .p(px(10.))
                        .flex()
                        .flex_col()
                        .rounded(px(crate::config::corners::control()))
                        .border_1()
                        .border_color(rgb(theme.active))
                        .bg(rgb(theme.surface))
                        .text_color(rgb(theme.foreground))
                        .shadow_lg()
                        .children(text.lines().take(60).map(|line| {
                            div()
                                .min_h(px(6.))
                                .whitespace_normal()
                                .child(line.to_owned())
                        })),
                ),
        ))
    }

    /// The signature above the caret, its active parameter bright.
    pub(super) fn render_signature(&self) -> Option<impl IntoElement> {
        let signature = self.help.signature.as_ref()?;
        let at = self.point_of(self.buffer.cursor)?;
        let theme = &self.theme;
        let label = &signature.label;
        let (before, active, after) = match &signature.active {
            Some(range) => (
                &label[..range.start],
                &label[range.clone()],
                &label[range.end..],
            ),
            None => (label.as_str(), "", ""),
        };
        let above = at - point(px(0.), self.painted.line_height * 1.6);
        Some(deferred(
            anchored().position(above).snap_to_window().child(
                div()
                    .debug_selector(|| "code-signature".into())
                    .max_w(px(640.))
                    .px(px(8.))
                    .py(px(3.))
                    .flex()
                    .flex_col()
                    .rounded(px(crate::config::corners::control()))
                    .border_1()
                    .border_color(rgb(theme.active))
                    .bg(rgb(theme.surface))
                    .text_color(rgb(theme.muted))
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .child(before.to_owned())
                            .child(
                                div()
                                    .text_color(rgb(theme.foreground))
                                    .font_weight(FontWeight::BOLD)
                                    .child(active.to_owned()),
                            )
                            .child(after.to_owned()),
                    )
                    .children(
                        signature
                            .documentation
                            .clone()
                            .map(|docs| div().whitespace_normal().child(docs)),
                    ),
            ),
        ))
    }

    /// The code actions offered, under the caret.
    pub(super) fn render_actions(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let actions = self.help.actions.as_ref()?;
        let at = self.point_of(self.buffer.cursor)?;
        let theme = &self.theme;
        let first = actions.selected.saturating_sub(SHOWN - 1);
        let rows: Vec<Stateful<Div>> = actions
            .titles
            .iter()
            .enumerate()
            .skip(first)
            .take(SHOWN)
            .map(|(index, title)| {
                div()
                    .id(("code-action", index))
                    .debug_selector(move || format!("code-action-{index}"))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(px(crate::config::corners::small()))
                    .cursor_pointer()
                    .when(index == actions.selected, |row| row.bg(rgb(theme.active)))
                    .hover(|row| row.bg(rgb(theme.active)))
                    .child(title.clone())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.help.actions = None;
                            cx.emit(LspAsk::ChooseAction { index });
                            cx.notify();
                        }),
                    )
            })
            .collect();
        let below = at + point(px(0.), self.painted.line_height);
        Some(deferred(
            anchored().position(below).snap_to_window().child(
                div()
                    .debug_selector(|| "code-actions".into())
                    .min_w(px(220.))
                    .max_w(px(560.))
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
}
