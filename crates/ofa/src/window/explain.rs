//! Explaining terminal output: the selected text, or the screen when nothing
//! is selected, goes to the active company's helper (`crate::assist`), and its
//! answer shows in a card over the terminal. Code goes the same way, from a
//! code tab's selection or file, or a file in the tree: [`Subject::Code`].
//!
//! The text leaves this machine only when the company file turned the helper
//! on (`[assistant] enabled = true`), and only after the user agrees in the
//! card, once for as long as the window stays open. Escapes are stripped and
//! secrets masked before it is sent, the helper has no tools, and its answer is
//! only shown or copied, never run.

use super::{Flash, HerdrWindow};
use crate::assist::context_compressor::{CompressionPolicy, ContextCompressor};
use crate::{
    assist,
    config::corners,
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};
use herdr_client::protocol::FrameData;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

/// Numbers each question, so an answer for a card the user closed is never
/// shown in the next one.
static QUESTIONS: AtomicU64 = AtomicU64::new(0);

/// What the card shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Card {
    /// Waiting for the user to agree to send `text`.
    Ask(String),
    /// The helper is answering question number `.0`.
    Busy(u64),
    Done(String),
    Failed(String),
}

/// What the helper is asked about: it picks the task and the card's title.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Subject {
    /// The terminal's selected text, or its screen.
    #[default]
    Terminal,
    /// Code, or an SQL query, from the file named `.0`.
    Code(String),
}

impl Subject {
    fn task(&self) -> assist::Task {
        match self {
            Self::Terminal => assist::Task::Explain,
            Self::Code(_) => assist::Task::Code,
        }
    }

    fn title(&self) -> String {
        match self {
            Self::Terminal => tr("Explain terminal output").to_owned(),
            Self::Code(name) => trf("Explain {} with AI", &[name]),
        }
    }

    /// `text` as the helper reads it. Terminal output is cut to its errors
    /// and what follows them; code is kept whole, under its file's name.
    fn input(&self, text: &str) -> String {
        match self {
            Self::Terminal => ContextCompressor::compress(text, CompressionPolicy::Balanced).text,
            Self::Code(name) => format!("File: {name}\n{text}"),
        }
    }
}

/// The card, and the company whose helper the user agreed to send text to
/// in this window. Agreement is per company: switching company asks again.
#[derive(Debug, Default)]
pub(crate) struct Explain {
    pub(crate) card: Option<Card>,
    consented: Option<String>,
    /// What the open card is about.
    subject: Subject,
}

/// Characters of the text shown in the card before it is sent.
const PREVIEW_LIMIT: usize = 600;

/// The text on `frame`, one line per row with trailing blanks dropped, and no
/// blank lines at the end.
pub(crate) fn screen_text(frame: &FrameData) -> String {
    let width = usize::from(frame.width).max(1);
    let rows: Vec<String> = frame
        .cells
        .chunks(width)
        .take(usize::from(frame.height))
        .map(|row| {
            let line: String = row
                .iter()
                .filter(|cell| !cell.skip)
                .map(|cell| {
                    if cell.symbol.is_empty() {
                        " "
                    } else {
                        cell.symbol.as_str()
                    }
                })
                .collect();
            line.trim_end().to_owned()
        })
        .collect();
    rows.join("\n").trim_end().to_owned()
}

impl HerdrWindow {
    /// The selected text, else the screen, as the helper's input.
    fn explain_input(&self) -> Option<String> {
        let surface = self.live.surface.as_deref()?;
        let selected = self.selection.as_ref().and_then(|selection| {
            selection
                .text(surface, self.cell_width, self.config.terminal.line_height())
                .ok()
                .filter(|text| !text.trim().is_empty())
        });
        selected
            .or_else(|| Some(screen_text(&surface.frame)))
            .filter(|text| !text.trim().is_empty())
    }

    /// Asks to explain the terminal's text: at once when the user has agreed
    /// for the active company in this window, else after the card's Send.
    pub(crate) fn explain_terminal(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.explain_input() else {
            self.show_flash(
                Flash::warning(tr("There is no terminal text to explain")),
                cx,
            );
            return;
        };
        self.ask_assistant(Subject::Terminal, text, false, cx);
    }

    /// Asks the helper about `text`: at once when the user has agreed for
    /// the active company in this window, else after the card's Send.
    /// `ask_first` shows the card anyway, for text the user has not seen.
    pub(crate) fn ask_assistant(
        &mut self,
        subject: Subject,
        text: String,
        ask_first: bool,
        cx: &mut Context<Self>,
    ) {
        if text.trim().is_empty() {
            self.show_flash(Flash::warning(assist::Error::NoInput.to_string()), cx);
            return;
        }
        self.explain.subject = subject;
        let company = crate::company::active(cx).slug.clone();
        if !ask_first && self.explain.consented.as_deref() == Some(company.as_str()) {
            self.start_explain(text, cx);
        } else {
            self.explain.card = Some(Card::Ask(text));
            cx.notify();
        }
    }

    /// The Send button: agrees for the active company in this window, then asks.
    fn confirm_explain(&mut self, cx: &mut Context<Self>) {
        let Some(Card::Ask(text)) = self.explain.card.take() else {
            return;
        };
        self.explain.consented = Some(crate::company::active(cx).slug.clone());
        self.start_explain(text, cx);
    }

    /// Runs the helper off the UI thread and shows what it answers.
    fn start_explain(&mut self, text: String, cx: &mut Context<Self>) {
        let question = QUESTIONS.fetch_add(1, Ordering::Relaxed);
        let company = crate::company::active(cx);
        self.explain.card = Some(Card::Busy(question));
        let subject = self.explain.subject.clone();
        let task = cx
            .background_executor()
            .spawn(async move { assist::ask(&company, subject.task(), &subject.input(&text)) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.explain.card == Some(Card::Busy(question)) {
                    this.explain.card = Some(match result {
                        Ok(answer) => Card::Done(answer.text),
                        Err(error) => Card::Failed(error.to_string()),
                    });
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn close_explain(&mut self, cx: &mut Context<Self>) {
        self.explain.card = None;
        cx.notify();
    }

    /// The card over the terminal, if one is open.
    pub(super) fn render_explain(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let card = self.explain.card.as_ref()?;
        let theme = &self.theme;
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px_3()
                .py(px(3.))
                .rounded(px(corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.surface))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(theme.active)))
                .child(label)
        };
        // Close is the card's x, named by its tooltip like the window's other icon buttons.
        let close = div()
            .id("terminal-explain-close")
            .debug_selector(|| "terminal-explain-close".into())
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded(px(corners::control()))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.active)))
            .tooltip(self.hint(tr("Close")))
            .child(
                svg()
                    .path("icons/x.svg")
                    .size(px(12.))
                    .text_color(rgb(crate::icons::tint_for("icons/x.svg", theme.subtext()))),
            )
            .on_click(cx.listener(|this, _, _, cx| this.close_explain(cx)));
        let mut buttons = div().flex().justify_end().gap_2();
        let body = match card {
            Card::Ask(text) => {
                buttons = buttons.child(
                    button("terminal-explain-send", tr("Send"))
                        .on_click(cx.listener(|this, _, _, cx| this.confirm_explain(cx))),
                );
                let shown: String = text.chars().take(PREVIEW_LIMIT).collect();
                let cut = text.chars().count() > PREVIEW_LIMIT;
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(tr(
                        "This text is sent to the model provider behind the company's helper, through Claude Code. Escapes are removed and secrets masked first. Nothing is sent until you press Send.",
                    ))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(theme.subtext()))
                            .child(if cut {
                                format!("{shown}\u{2026}")
                            } else {
                                shown
                            }),
                    )
            }
            Card::Busy(_) => div()
                .text_color(rgb(theme.subtext()))
                .child(tr("Asking the helper\u{2026}")),
            Card::Done(text) => {
                let copied = text.clone();
                buttons = buttons.child(button("terminal-explain-copy", tr("Copy text")).on_click(
                    cx.listener(move |_, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                    }),
                ));
                div().flex().flex_col().gap_2().child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme.subtext()))
                        .child(tr("An AI wrote this from untrusted output. Check it before you run anything.")),
                ).child(text.clone())
            }
            Card::Failed(message) => div()
                .text_color(rgb(theme.ink(theme.palette[1])))
                .child(message.clone()),
        };
        Some(
            crate::popup_style::popup(div(), theme)
                .id("terminal-explain")
                .debug_selector(|| "terminal-explain".into())
                .absolute()
                .right(px(16.))
                .bottom(px(16.))
                .w(px(420.))
                .max_h(px(320.))
                .occlude()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .text_color(rgb(theme.foreground))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.explain.subject.title()),
                )
                .child(
                    div()
                        .id("terminal-explain-body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(body),
                )
                .child(buttons.child(close)),
        )
    }
}
