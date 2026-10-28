//! A code tab draws its header, its editor, and its outline; the editor
//! draws its own text.

use super::{CodeView, edit::State};
use crate::{
    HerdrWindow,
    browser::{Slot, Tab, TabId},
};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

/// The outline's share of the tab, so a narrow group keeps room for code.
const OUTLINE_WIDTH: f32 = 240.;
/// Below this width the outline stays hidden whatever its toggle says.
const OUTLINE_MIN_TAB_WIDTH: f32 = 640.;

/// Records a tab's width as it lays out, and draws again when that moves it
/// across the outline's threshold, so the outline follows on the next frame.
fn measure(width: Rc<Cell<f32>>) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let now = f32::from(bounds.size.width);
            let before = width.replace(now);
            if (before >= OUTLINE_MIN_TAB_WIDTH) != (now >= OUTLINE_MIN_TAB_WIDTH) {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

impl HerdrWindow {
    fn code_outline(&self, id: TabId, view: &CodeView, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        div()
            .flex_none()
            .w(px(OUTLINE_WIDTH))
            .border_l_1()
            .border_color(rgb(theme.active))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(10.))
                    .py(px(6.))
                    .text_color(rgb(theme.muted))
                    .child(crate::i18n::trf(
                        "Outline \u{00b7} {}",
                        &[&view.entries.len()],
                    )),
            )
            .child(
                uniform_list(
                    "code-outline",
                    view.entries.len(),
                    cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                        let Some(view) = this.code_views.get(&id) else {
                            return Vec::new();
                        };
                        range
                            .filter_map(|index| {
                                let entry = view.entries.get(index)?;
                                let line = entry.line;
                                Some(
                                    div()
                                        .id(index)
                                        .debug_selector(move || format!("code-outline-{index}"))
                                        .px(px(10.))
                                        .py(px(2.))
                                        .flex()
                                        .gap(px(8.))
                                        .cursor_pointer()
                                        .hover(|row| row.bg(rgb(this.theme.active)))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .child(entry.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex_none()
                                                .text_color(rgb(this.theme.muted))
                                                .child(entry.kind.label()),
                                        )
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let Some(view) = this.code_views.get(&id) else {
                                                return;
                                            };
                                            window.focus(&view.focus, cx);
                                            view.editor
                                                .update(cx, |editor, cx| editor.go_to(line, cx));
                                        })),
                                )
                            })
                            .collect()
                    }),
                )
                .flex_1()
                .min_h_0(),
            )
    }

    /// The definitions holding the caret, outermost first, as breadcrumbs
    /// under the header: each goes to its line when clicked.
    fn code_breadcrumbs(&self, id: TabId, view: &CodeView, cx: &mut Context<Self>) -> Option<Div> {
        let editor = view.editor.read(cx);
        let caret = editor.caret_line().saturating_sub(1) as usize;
        let holding: Vec<(String, u32)> = view
            .entries
            .iter()
            .filter(|entry| {
                let start = entry.line.saturating_sub(1) as usize;
                start == caret || editor.block_holds(start, caret)
            })
            .map(|entry| (entry.name.clone(), entry.line))
            .take(8)
            .collect();
        if holding.is_empty() {
            return None;
        }
        let theme = &self.theme;
        let mut bar = div()
            .debug_selector(|| "code-breadcrumbs".into())
            .flex_none()
            .px(px(10.))
            .py(px(2.))
            .flex()
            .items_center()
            .gap(px(4.))
            .overflow_hidden()
            .text_color(rgb(theme.muted))
            .child(div().flex_none().child(editor.name().to_owned()));
        for (index, (name, line)) in holding.into_iter().enumerate() {
            bar = bar.child(div().flex_none().child("\u{203a}")).child(
                div()
                    .id(("code-breadcrumb", index))
                    .debug_selector(move || format!("code-breadcrumb-{index}"))
                    .flex_none()
                    .max_w(px(240.))
                    .truncate()
                    .cursor_pointer()
                    .hover(|crumb| crumb.text_color(rgb(theme.foreground)))
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(view) = this.code_views.get(&id) {
                            window.focus(&view.focus, cx);
                            view.editor.update(cx, |editor, cx| editor.go_to(line, cx));
                        }
                    })),
            );
        }
        Some(bar)
    }

    fn code_header(&self, id: TabId, tab: &Tab, view: &CodeView, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let editor = view.editor.read(cx);
        let path = tab
            .location
            .as_ref()
            .map(crate::browser::Location::display)
            .unwrap_or_default();
        let status = if editor.is_saving() {
            Some((crate::i18n::tr("Saving\u{2026}").to_owned(), theme.muted))
        } else if let Some(error) = &editor.save_error {
            Some((
                crate::i18n::trf("Not saved: {}", &[error]),
                theme.palette[1],
            ))
        } else if editor.conflict {
            Some((
                crate::i18n::tr("Changed on disk").to_owned(),
                theme.palette[3],
            ))
        } else {
            editor
                .is_dirty()
                .then(|| (crate::i18n::tr("Unsaved").to_owned(), theme.palette[3]))
        };
        let ready = editor.state == State::Ready;
        let dirty = editor.is_dirty();
        let conflict = editor.conflict;
        let button = |label: &'static str, selector: &'static str| {
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .flex_none()
                .px_2()
                .py_1()
                .rounded(px(crate::config::corners::CONTROL))
                .cursor_pointer()
                .hover(|button| button.bg(rgb(theme.active)))
                .child(label)
        };
        div()
            .flex_none()
            .px(px(10.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(theme.muted))
                    .child(path),
            )
            .children(editor.diagnostic_summary().map(|summary| {
                div()
                    .debug_selector(|| "code-diagnostics".into())
                    .flex_none()
                    .text_color(rgb(theme.ink(theme.palette[1])))
                    .child(summary)
            }))
            .children(status.map(|(text, color)| {
                div()
                    .debug_selector(|| "code-status".into())
                    .flex_none()
                    .text_color(rgb(theme.ink(color)))
                    .child(text)
            }))
            .when(ready && conflict, |header| {
                header.child(button(crate::i18n::tr("Reload"), "code-reload").on_click(
                    cx.listener(move |this, _, _, cx| {
                        if let Some(view) = this.code_views.get(&id) {
                            view.editor.update(cx, |editor, cx| editor.reload(cx));
                        }
                    }),
                ))
            })
            .when(ready && (dirty || conflict), |header| {
                header.child(
                    button(crate::i18n::tr("Save"), "code-save").on_click(cx.listener(
                        move |this, _, _, cx| {
                            if let Some(view) = this.code_views.get(&id) {
                                view.editor.update(cx, |editor, cx| editor.save(cx));
                            }
                        },
                    )),
                )
            })
            .when(super::preview::is_markdown(editor.path()), |header| {
                header.child(
                    button(
                        if view.markdown.on {
                            crate::i18n::tr("Hide Preview")
                        } else {
                            crate::i18n::tr("Preview")
                        },
                        "code-markdown-toggle",
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.toggle_markdown_preview(id, cx)),
                    ),
                )
            })
            .when(ready, |header| {
                header.child(
                    button(
                        if editor.blame_on() {
                            crate::i18n::tr("Hide Blame")
                        } else {
                            crate::i18n::tr("Blame")
                        },
                        "code-blame-toggle",
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(view) = this.code_views.get(&id) {
                            view.editor.update(cx, |editor, cx| editor.toggle_blame(cx));
                        }
                    })),
                )
            })
            .child(
                button(
                    if view.outline {
                        crate::i18n::tr("Hide Outline")
                    } else {
                        crate::i18n::tr("Outline")
                    },
                    "code-outline-toggle",
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(view) = this.code_views.get_mut(&id) {
                        view.outline = !view.outline;
                        cx.notify();
                    }
                })),
            )
            .child(
                button(crate::i18n::tr("Open in Editor"), "code-open-editor").on_click(
                    cx.listener(move |this, _, _, cx| this.open_code_view_in_editor(id, cx)),
                ),
            )
    }

    fn render_code(&self, id: TabId, tab: &Tab, cx: &mut Context<Self>) -> AnyElement {
        let Some(view) = self.code_views.get(&id) else {
            return div().into_any_element();
        };
        view.editor.update(cx, |editor, cx| {
            editor.set_appearance(&self.config.terminal, &self.theme, cx);
            editor.set_saving(&self.config.code);
            editor.set_inline_blame(self.config.code.inline_blame, cx);
        });
        let outline = view.outline
            && !view.entries.is_empty()
            && !view.markdown.on
            && view.width.get() >= OUTLINE_MIN_TAB_WIDTH;
        let path = view.editor.read(cx).path().to_owned();
        let body = match super::preview::is_image(&path) {
            true => self.image_preview(&path).into_any_element(),
            false => div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(div().flex_1().min_w_0().child(view.editor.clone()))
                .children(self.markdown_preview(view))
                .when(outline, |row| row.child(self.code_outline(id, view, cx)))
                .into_any_element(),
        };
        div()
            .debug_selector(|| "code-view".into())
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(measure(view.width.clone()))
            .child(self.code_header(id, tab, view, cx))
            .children(self.code_breadcrumbs(id, view, cx))
            .children(self.render_symbol_rename(id, cx))
            .child(body)
            .children(self.render_references(id, cx))
            .children(self.render_debug_panel(cx))
            .into_any_element()
    }

    /// A code tab, drawn in `slot` where a page would be.
    pub(crate) fn render_code_tab(
        &self,
        slot: Slot,
        tab: &Tab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = tab.id;
        if !self.code_views.contains_key(&id) {
            return div()
                .id(SharedString::from(slot.selector("code-loading")))
                .size_full()
                .into_any_element();
        }
        div()
            .id(SharedString::from(slot.selector("code-tab")))
            .size_full()
            .min_w_0()
            .bg(rgb(self.theme.background))
            .child(self.render_code(id, tab, cx))
            .into_any_element()
    }
}
