//! The question a Claude Code agent waits on, answered from its chat. While
//! the agent is blocked and its pane's cells, which the window keeps for the
//! focused tab whether it draws the terminal or the chat, show a readable
//! menu, the composer's place shows the question with a button per choice.
//! A tap reads the pane again and presses the keys a person would press
//! there; a menu that changed meanwhile is refused, never answered blind.
//! The menu is read on the window tick, only when the pane's content
//! revision moves; drawing only reads what that prepared.

use super::{Key, Target};
use crate::{
    HerdrWindow,
    agent_prompt::{self, Choose, Prompt},
    i18n::tr,
    window::Flash,
};
use gpui::{prelude::*, *};
use herdr_client::protocol::AgentStatus;

/// Lines of the card's question and choices shown before they scroll.
const MENU_LINES: f32 = 10.;

/// Why a tap on a choice pressed nothing.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Answer(#[from] agent_prompt::Error),
    /// The pane shows no menu, or the screen a tap already answered.
    #[error("{}", tr("The question was already answered."))]
    Answered,
    #[error("{}", tr("OFA is not connected to a terminal."))]
    NotConnected,
    #[error(transparent)]
    Send(#[from] herdr_client::Error),
}

/// The menu last read from a blocked chat's pane, and from which revision.
#[derive(Debug)]
pub(super) struct Question {
    key: Key,
    revision: u64,
    prompt: Option<Prompt>,
}

impl HerdrWindow {
    /// The content revision of `key`'s pane in the surface the window holds.
    fn question_revision(&self, key: &Key) -> Option<u64> {
        let endpoint = self.endpoints.get(self.selected_endpoint)?;
        let surface = self.live.surface.as_deref()?;
        if endpoint.id != key.endpoint || surface.boot_id != key.boot {
            return None;
        }
        surface
            .panes
            .iter()
            .find(|pane| pane.pane_id == key.pane)
            .map(|pane| pane.content_revision)
    }

    /// Reads the shown chat's menu again when its agent is blocked and its
    /// pane changed; returns whether what the card shows changed.
    pub(super) fn sync_chat_question(&mut self) -> bool {
        let blocked = self
            .chats
            .shown
            .as_ref()
            .filter(|target| target.status == AgentStatus::Blocked)
            .map(|target| target.key.clone());
        let read = blocked.and_then(|key| Some((self.question_revision(&key)?, key)));
        let Some((revision, key)) = read else {
            return self
                .chats
                .question
                .take()
                .is_some_and(|question| question.prompt.is_some());
        };
        let current = self.chats.question.as_ref();
        if current.is_some_and(|question| question.key == key && question.revision == revision) {
            return false;
        }
        let prompt = self
            .live
            .surface
            .as_deref()
            .and_then(|surface| agent_prompt::on_surface(surface, &key.pane));
        let changed = current.is_none_or(|question| question.prompt != prompt);
        self.chats.question = Some(Question {
            key,
            revision,
            prompt,
        });
        changed
    }

    /// The menu the card shows for `target`, if one was read.
    pub(super) fn chat_question(&self, target: &Target) -> Option<&Prompt> {
        self.chats
            .question
            .as_ref()
            .filter(|question| question.key == target.key)?
            .prompt
            .as_ref()
    }

    /// The card's one choice that takes words, which Enter in the composer
    /// answers with what was typed; `None` when there is not exactly one.
    pub(super) fn typed_choice(&self, target: &Target) -> Option<u32> {
        let mut words = self
            .chat_question(target)?
            .choices
            .iter()
            .filter(|choice| choice.text);
        let choice = words.next()?;
        words.next().is_none().then_some(choice.number)
    }

    /// Takes choice `number` of the menu the card shows; a choice that takes
    /// words takes what the composer holds.
    pub(super) fn answer_chat_question(&mut self, number: u32, cx: &mut Context<Self>) {
        let Some(target) = self.chats.shown.clone() else {
            return;
        };
        let Some(shown) = self.chat_question(&target).cloned() else {
            return;
        };
        let Some(choice) = shown.choices.into_iter().find(|c| c.number == number) else {
            return;
        };
        let words = choice.text;
        let text = words
            .then_some(self.chats.composer.as_ref())
            .flatten()
            .map(|composer| composer.read(cx).text().to_owned());
        let choose = Choose {
            question: shown.question,
            number,
            label: choice.label,
            text,
        };
        match self.press_chat_answer(&target.key, choose) {
            Ok(()) => {
                if words && let Some(composer) = self.chats.composer.clone() {
                    composer.update(cx, |input, cx| input.clear(cx));
                    self.sync_chat_draft(cx);
                }
            }
            Err(error) => self.show_flash(Flash::warning(error.to_string()), cx),
        }
        cx.notify();
    }

    /// Reads `key`'s pane again, refuses a menu that is not the one `choose`
    /// was picked from or a screen already answered, then sends the keys.
    fn press_chat_answer(&mut self, key: &Key, choose: Choose) -> Result<(), Error> {
        let revision = self.question_revision(key).ok_or(Error::Answered)?;
        if self.chats.answered.as_ref() == Some(&(key.clone(), revision)) {
            return Err(Error::Answered);
        }
        let now = self
            .live
            .surface
            .as_deref()
            .and_then(|surface| agent_prompt::on_surface(surface, &key.pane))
            .ok_or(Error::Answered)?;
        let plan = agent_prompt::plan(&now, choose)?;
        let handle = self
            .endpoints
            .get(self.selected_endpoint)
            .and_then(|endpoint| endpoint.connection.handle.as_ref())
            .ok_or(Error::NotConnected)?;
        // Kept before sending: a typed answer whose Enter fails to queue
        // has its words in already, and a second tap would type them again.
        self.chats.answered = Some((key.clone(), revision));
        for events in agent_prompt::messages(plan) {
            handle.send_input(&key.boot, &key.pane, events)?;
        }
        Ok(())
    }

    /// The card in the composer's place: the question, a button per choice,
    /// the composer when a choice takes words, and the way to the terminal.
    pub(super) fn chat_question_card(
        &self,
        prompt: &Prompt,
        field: Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        // A long menu scrolls inside the card, so the composer and the way to
        // the terminal stay on screen in a short window.
        let mut menu = div()
            .id("chat-question-menu")
            .debug_selector(|| "chat-question-menu".into())
            .flex()
            .flex_col()
            .gap(px(6.))
            .max_h(px(self.config.ui.line_height() * MENU_LINES))
            .overflow_y_scroll();
        for line in &prompt.question {
            menu = menu.child(
                div()
                    .flex_none()
                    .text_color(rgb(theme.foreground))
                    .child(line.clone()),
            );
        }
        for (index, choice) in prompt.choices.iter().enumerate() {
            let number = choice.number;
            let mut button = div()
                .id(("chat-choice", index))
                .debug_selector(move || format!("chat-choice-{number}"))
                .flex_none()
                .px(px(10.))
                .py(px(4.))
                .flex()
                .flex_col()
                .rounded(px(crate::config::corners::control()))
                .child(format!("{number}. {}", choice.label));
            if let Some(detail) = &choice.detail {
                button = button.child(div().text_color(rgb(theme.muted)).child(detail.clone()));
            }
            let tone = if index == prompt.selected {
                crate::button_style::accent(theme)
            } else {
                theme.muted
            };
            menu = menu.child(
                crate::button_style::tinted(button, theme, tone, true).on_click(
                    cx.listener(move |this, _, _, cx| this.answer_chat_question(number, cx)),
                ),
            );
        }
        let mut card = div()
            .debug_selector(|| "chat-question".into())
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(menu);
        if prompt.choices.iter().any(|choice| choice.text) {
            card = card.child(field);
        }
        card.child(
            div().flex().justify_end().child(
                self.chat_button(tr("Answer in terminal"), "chat-answer")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.answer_in_terminal(window, cx)),
                    ),
            ),
        )
    }
}
