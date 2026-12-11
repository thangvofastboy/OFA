//! Answering a blocked agent's numbered question right from Desktop Chat.

use super::{Target, drafts::Drafts};
use crate::HerdrWindow;
use crate::agent_prompt::{self, Choose, Prompt};
use crate::i18n::tr;
use gpui::{prelude::*, *};

impl HerdrWindow {
    /// Reads a numbered prompt from `target`'s pane on the active terminal surface.
    pub(super) fn blocked_chat_prompt(&self, target: &Target) -> Option<Prompt> {
        let surface = self
            .live
            .surface
            .as_deref()
            .filter(|frame| frame.boot_id == target.key.boot)?;
        let pane = surface
            .panes
            .iter()
            .find(|pane| pane.pane_id == target.key.pane)?;
        let cropped = crate::remote::crop_frame(&surface.frame, pane.inner_rect);
        let text = crate::remote::frame_plain_text(&cropped);
        agent_prompt::read(&text)
    }

    /// Re-reads `target`'s prompt and sends the arrow/paste/enter events for `choose`.
    pub(super) fn answer_chat_prompt(
        &mut self,
        target: &Target,
        choose: Choose,
        used_composer: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self.blocked_chat_prompt(target) else {
            self.show_flash(
                crate::window::Flash::warning(tr("The question changed; check the terminal.")),
                cx,
            );
            return;
        };
        let planned = match agent_prompt::plan(&current, choose) {
            Ok(planned) => planned,
            Err(_) => {
                self.show_flash(
                    crate::window::Flash::warning(tr("The question changed; check the terminal.")),
                    cx,
                );
                return;
            }
        };
        let Some(handle) = self.endpoints[self.selected_endpoint]
            .connection
            .handle
            .as_ref()
        else {
            self.show_flash(
                crate::window::Flash::warning(crate::Error::NotConnected.to_string()),
                cx,
            );
            return;
        };
        let events = agent_prompt::plan_events(planned);
        match handle.send_input(&target.key.boot, &target.key.pane, events) {
            Ok(()) => {
                if used_composer {
                    if let Some(composer) = self.chats.composer.clone() {
                        composer.update(cx, |input, cx| input.clear(cx));
                    }
                    if let Some((place, session)) = &self.chats.draft_target {
                        self.chats.draft_seen =
                            Drafts::record(cx, place, session, "", self.chats.draft_seen);
                    }
                }
            }
            Err(error) => {
                self.show_flash(crate::window::Flash::warning(error.to_string()), cx);
            }
        }
        cx.notify();
    }

    /// Renders a blocked agent's numbered question card with one-click choice buttons.
    pub(super) fn render_blocked_prompt(
        &self,
        target: &Target,
        prompt: Prompt,
        composer_field: Option<Div>,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = &self.theme;
        let has_text_choice = prompt.choices.iter().any(|choice| choice.text);
        let question_text = prompt.question.join("\n");
        let target_clone = target.clone();
        let composer = self.chats.composer.clone();
        let mut choices_row = div().flex().flex_wrap().items_center().gap(px(6.));
        for (index, choice) in prompt.choices.iter().enumerate() {
            let selected = index == prompt.selected;
            let button_label: SharedString = format!("{}. {}", choice.number, choice.label).into();
            let selector = format!("chat-choice-{}", choice.number);
            let question = prompt.question.clone();
            let choice_num = choice.number;
            let choice_label = choice.label.clone();
            let takes_text = choice.text;
            let answer_target = target_clone.clone();
            let composer_handle = composer.clone();
            let button = div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .flex_none()
                .px(px(10.))
                .py(px(4.))
                .rounded(px(crate::config::corners::control()))
                .child(button_label);
            let button = crate::button_style::tinted(
                button,
                theme,
                crate::button_style::accent(theme),
                selected,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                let typed = takes_text
                    .then(|| {
                        composer_handle
                            .as_ref()
                            .map(|c| c.read(cx).text().to_owned())
                    })
                    .flatten()
                    .filter(|text| !text.trim().is_empty());
                if takes_text && typed.is_none() {
                    this.answer_in_terminal(window, cx);
                    return;
                }
                this.answer_chat_prompt(
                    &answer_target,
                    Choose {
                        question: question.clone(),
                        number: choice_num,
                        label: choice_label.clone(),
                        text: typed,
                    },
                    takes_text,
                    cx,
                );
            }));
            choices_row = choices_row.child(button);
        }

        let mut card = div()
            .debug_selector(|| "chat-blocked".into())
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .debug_selector(|| "chat-question".into())
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(rgb(theme.ink(theme.palette[1])))
                            .child(if question_text.is_empty() {
                                tr("Waiting for your choice").to_owned()
                            } else {
                                question_text
                            }),
                    )
                    .child(
                        self.chat_button(tr("Answer in terminal"), "chat-answer")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.answer_in_terminal(window, cx)
                            })),
                    ),
            );
        if has_text_choice && let Some(field) = composer_field {
            card = card.child(field);
        }
        card.child(choices_row)
    }
}
