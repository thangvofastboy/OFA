//! Draws a catalog row's form: its label, its template, a field or chips
//! for each slot, the reason a value was refused, and the buttons.

use super::form::{Field, placeholder, typeable};
use crate::i18n::tr;
use crate::{HerdrWindow, claude_commands::SlotKind, fonts::StyledFont};
use gpui::{prelude::*, *};

impl HerdrWindow {
    pub(in crate::menu) fn render_claude_form(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let Some(form) = &self.menu.claude_form else {
            return div();
        };
        let chip = |id: ElementId, label: SharedString, chosen: bool, enabled: bool| {
            div()
                .id(id)
                .px(px(8.))
                .py(px(3.))
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .when(chosen, |chip| chip.bg(rgb(theme.active)))
                .when(enabled, |chip| {
                    chip.cursor_pointer().hover(|s| s.bg(rgb(theme.active)))
                })
                .when(!enabled, |chip| chip.text_color(rgb(theme.muted)))
                .child(label)
        };
        let mut body = div()
            .debug_selector(|| "claude-form".into())
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(8.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr(form.row.label)),
            )
            .child(
                div()
                    .text_color(rgb(theme.muted))
                    .text_font(&self.config.terminal)
                    .child(form.row.template),
            )
            .when(form.row.opens_in_pane(), |body| {
                body.child(
                    div()
                        .debug_selector(|| "claude-form-in-pane".into())
                        .text_color(rgb(theme.muted))
                        .child(tr("This opens in Claude's pane; continue there.")),
                )
            });
        for (index, (slot, field)) in form.row.slots.iter().zip(&form.fields).enumerate() {
            let mut section = div().flex().flex_col().gap(px(4.));
            match (field, slot.kind) {
                (Field::Choice(chosen), SlotKind::Choice(options)) => {
                    section = section.child(div().flex().flex_wrap().gap(px(6.)).children(
                        options.iter().enumerate().map(|(at, &option)| {
                            chip(
                                ("claude-form-choice", index * 64 + at).into(),
                                option.into(),
                                *chosen == Some(option),
                                true,
                            )
                            .debug_selector(move || format!("claude-form-choice-{index}-{option}"))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.choose_claude_slot(index, option, cx);
                                },
                            ))
                        }),
                    ));
                }
                (Field::Text(input), kind) => {
                    section = section
                        .child(div().text_color(rgb(theme.muted)).child(placeholder(kind)))
                        .child(input.clone());
                    if let Some(note) = form.profile_note.filter(|_| kind == SlotKind::ProfileName)
                    {
                        section = section.child(div().text_color(rgb(theme.muted)).child(note));
                    }
                    if kind == SlotKind::ProfileName && !form.profiles.is_empty() {
                        let hidden = form.profiles.iter().any(|name| !typeable(name));
                        section = section.child(div().flex().flex_wrap().gap(px(6.)).children(
                            form.profiles.iter().enumerate().map(|(at, name)| {
                                let enabled = typeable(name);
                                let picked = name.clone();
                                chip(
                                    ("claude-form-profile", index * 1024 + at).into(),
                                    name.clone().into(),
                                    false,
                                    enabled,
                                )
                                .when(enabled, |chip| {
                                    chip.on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.pick_claude_profile(index, &picked, window, cx);
                                    }))
                                })
                            }),
                        ));
                        if hidden {
                            section = section.child(div().text_color(rgb(theme.muted)).child(tr(
                                "Greyed names use characters a command cannot carry; rename them in claude-swap first.",
                            )));
                        }
                    }
                }
                (Field::Choice(_), _) => {}
            }
            body = body.child(section);
        }
        if form.row.is_custom() {
            body = body.child(div().text_color(rgb(theme.muted)).child(tr(
                "Words of letters, digits, dots, dashes and underscores, separated by spaces. Always confirmed before typing.",
            )));
        }
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .p(px(8.))
                .rounded(px(crate::config::corners::control()))
                .when(primary, |button| button.bg(rgb(theme.active)))
                .when(!primary, |button| button.hover(|s| s.bg(rgb(theme.active))))
                .cursor_pointer()
                .child(label)
        };
        body.children(form.error.clone().map(|error| {
            div()
                .debug_selector(|| "claude-form-error".into())
                .p(px(8.))
                .bg(rgb(theme.active))
                .child(error)
        }))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    button("claude-form-submit", tr("Continue"), true).on_click(cx.listener(
                        |this, _, window, cx| {
                            cx.stop_propagation();
                            this.submit_claude_form(window, cx);
                        },
                    )),
                )
                .child(
                    button("claude-form-cancel", tr("Cancel"), false).on_click(cx.listener(
                        |this, _, window, cx| {
                            cx.stop_propagation();
                            this.dismiss_menu(window, cx);
                        },
                    )),
                ),
        )
    }
}
