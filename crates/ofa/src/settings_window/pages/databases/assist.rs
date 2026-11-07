//! Explaining the typed query with the company's helper (`crate::assist`):
//! what it returns or changes, its risks, and why it failed when the
//! connection's last answer was an error. As with the terminal's Explain,
//! nothing leaves the machine until Send, once per company for as long as
//! the page lives; secrets are masked first, the model has no tools, and
//! its answer is only shown or copied, never run.
use super::{DatabasesPage, ui};
use crate::{assist, databases::Connection, i18n::tr};
use gpui::{prelude::*, *};

/// Characters of the text shown in the card before it is sent.
const PREVIEW_LIMIT: usize = 600;

/// What the card under the query field shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Card {
    /// Waiting for the user to agree to send `.0`.
    Ask(String),
    /// The helper is answering question number `.0`.
    Busy(u64),
    Done(String),
    Failed(String),
}

/// The card, and the company whose helper the user agreed to send to.
#[derive(Debug, Default)]
pub(super) struct Ai {
    pub(super) card: Option<Card>,
    consented: Option<String>,
    /// Numbers each question, so a late answer never lands in a newer card.
    asked: u64,
}

/// What the helper reads: the query under a name that says its database,
/// and the database's error for it when the last run failed.
pub(super) fn input(connection: &Connection, sql: &str, error: Option<&str>) -> String {
    let mut text = format!("File: query.sql ({})\n{sql}", connection.kind.label());
    if let Some(error) = error {
        text.push_str("\n-- The database answered: ");
        text.push_str(error);
    }
    text
}

impl DatabasesPage {
    /// Asks the helper about the query field's text against the open
    /// connection: at once when the user agreed for the active company,
    /// else after the card's Send.
    pub(super) fn explain_query(&mut self, cx: &mut Context<Self>) {
        let (Some(field), Some(connection)) = (&self.query, self.open_connection()) else {
            return;
        };
        let sql = field.read(cx).text().trim().to_owned();
        if sql.is_empty() {
            self.ai.card = Some(Card::Failed(assist::Error::NoInput.to_string()));
            cx.notify();
            return;
        }
        let text = input(&connection, &sql, self.last_error(&connection.id));
        let company = crate::company::active(cx).slug.clone();
        if self.ai.consented.as_deref() == Some(company.as_str()) {
            self.start_ai(text, cx);
        } else {
            self.ai.card = Some(Card::Ask(text));
            cx.notify();
        }
    }

    /// The Send button: agrees for the active company, then asks.
    pub(super) fn confirm_ai(&mut self, cx: &mut Context<Self>) {
        let Some(Card::Ask(text)) = self.ai.card.take() else {
            return;
        };
        self.ai.consented = Some(crate::company::active(cx).slug.clone());
        self.start_ai(text, cx);
    }

    /// Runs the helper off the UI thread and shows what it answers.
    fn start_ai(&mut self, text: String, cx: &mut Context<Self>) {
        self.ai.asked = self.ai.asked.wrapping_add(1);
        let question = self.ai.asked;
        self.ai.card = Some(Card::Busy(question));
        let company = crate::company::active(cx);
        let task = cx
            .background_executor()
            .spawn(async move { assist::ask(&company, assist::Task::Code, &text) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.ai.card == Some(Card::Busy(question)) {
                    this.ai.card = Some(match result {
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

    /// The card under the query field, while one is open.
    pub(super) fn ai_view(&self, index: usize, cx: &mut Context<Self>) -> Option<Div> {
        let card = self.ai.card.as_ref()?;
        let theme = &self.theme;
        let button = |id: &str, label: &'static str| {
            ui::button(theme, format!("databases-ai-{id}-{index}"), label, true)
        };
        let mut buttons = div().flex().justify_end().gap(px(6.));
        let body = match card {
            Card::Ask(text) => {
                buttons = buttons.child(
                    button("send", tr("Send"))
                        .on_click(cx.listener(|this, _, _, cx| this.confirm_ai(cx))),
                );
                let shown: String = text.chars().take(PREVIEW_LIMIT).collect();
                let cut = text.chars().count() > PREVIEW_LIMIT;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(tr(
                        "This text is sent to the model provider behind the company's helper, through Claude Code. Escapes are removed and secrets masked first. Nothing is sent until you press Send.",
                    ))
                    .child(
                        div()
                            .text_color(rgb(theme.subtext()))
                            .child(if cut { format!("{shown}\u{2026}") } else { shown }),
                    )
            }
            Card::Busy(_) => div()
                .text_color(rgb(theme.subtext()))
                .child(tr("Asking the helper\u{2026}")),
            Card::Done(text) => {
                let copied = text.clone();
                buttons = buttons.child(button("copy", tr("Copy text")).on_click(cx.listener(
                    move |_, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                    },
                )));
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().text_color(rgb(theme.subtext())).child(tr(
                        "An AI wrote this from untrusted output. Check it before you run anything.",
                    )))
                    .child(text.clone())
            }
            Card::Failed(message) => div()
                .text_color(rgb(theme.ink(theme.palette[1])))
                .child(message.clone()),
        };
        Some(
            div()
                .debug_selector(move || format!("databases-ai-{index}"))
                .flex()
                .flex_col()
                .gap(px(6.))
                .my(px(4.))
                .p(px(8.))
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .text_size(rems(12. / 16.))
                .child(body)
                .child(
                    buttons.child(button("close", tr("Close")).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.ai.card = None;
                            cx.notify();
                        },
                    ))),
                ),
        )
    }
}
