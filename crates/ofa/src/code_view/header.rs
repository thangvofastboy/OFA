//! A code tab's header and status bar, laid out as an IDE's: the header
//! names the file with its kind's icon, its folder quieter beside it, and
//! a dot while it has unsaved changes; the problems and save state show as
//! small chips, and the tab's tools are icons with tooltips. The status bar
//! under the text says where the caret is, the selection, the indentation,
//! the line endings, the language and whether a language server speaks it.
use super::{CodeView, edit::State};
use crate::{
    HerdrWindow,
    browser::TabId,
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};
use std::path::Path;

const HEADER_HEIGHT: f32 = 32.;
const STATUS_HEIGHT: f32 = 22.;
const ICON: f32 = 14.;

impl HerdrWindow {
    /// A square icon button of the header, lit while `on`.
    fn code_tool(
        &self,
        selector: &'static str,
        icon: &'static str,
        hint: &'static str,
        on: bool,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(selector)
            .debug_selector(move || selector.into())
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(crate::config::corners::control()))
            .cursor_pointer()
            .when(on, |button| button.bg(rgb(theme.active)))
            .hover(|button| button.bg(rgb(theme.active)))
            .tooltip(self.hint(hint))
            .child(svg().path(icon).size(px(ICON)).text_color(rgb(if on {
                theme.foreground
            } else {
                theme.muted
            })))
    }

    /// A small rounded chip of the header, in `colour`.
    fn code_chip(&self, selector: &'static str, text: String, colour: u32) -> Div {
        let theme = &self.theme;
        div()
            .debug_selector(move || selector.into())
            .flex_none()
            .px(px(7.))
            .py(px(1.))
            .rounded_full()
            .bg(rgb(colour).opacity(0.16))
            .text_color(rgb(theme.ink(colour)))
            .text_size(px(self.config.ui.size * 0.92))
            .child(text)
    }

    pub(super) fn code_header(&self, id: TabId, view: &CodeView, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let editor = view.editor.read(cx);
        let path = editor.path();
        let name = editor.name().to_owned();
        let folder = path
            .parent()
            .map(|folder| match self.ide_root() {
                Some(root) => folder
                    .strip_prefix(&root)
                    .map(Path::to_owned)
                    .unwrap_or_else(|_| folder.to_owned()),
                None => folder.to_owned(),
            })
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default();
        let icon_colour = self.file_icon_colour(&name);
        let ready = editor.state == State::Ready;
        let dirty = editor.is_dirty();
        let conflict = editor.conflict;
        let saving = (if editor.is_saving() {
            Some((tr("Saving\u{2026}").to_owned(), theme.palette[4]))
        } else if let Some(error) = &editor.save_error {
            Some((trf("Not saved: {}", &[error]), theme.palette[1]))
        } else if conflict {
            Some((tr("Changed on disk").to_owned(), theme.palette[3]))
        } else {
            None
        })
        .map(|(text, colour)| self.code_chip("code-status", text, colour));
        let problems = editor
            .diagnostic_summary()
            .map(|summary| self.code_chip("code-diagnostics", summary, theme.palette[1]));
        let blame_on = editor.blame_on();
        let markdown = super::preview::is_markdown(path);
        div()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .border_b_1()
            .border_color(rgb(theme.active))
            .bg(self.fill().ground())
            .child(
                svg()
                    .path("icons/file.svg")
                    .size(px(ICON))
                    .flex_none()
                    .text_color(rgb(icon_colour)),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(320.))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(name),
            )
            .when(dirty, |header| {
                header.child(
                    div()
                        .debug_selector(|| "code-unsaved".into())
                        .flex_none()
                        .size(px(7.))
                        .rounded_full()
                        .bg(rgb(theme.ink(theme.palette[3]))),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(theme.muted))
                    .text_size(px(self.config.ui.size * 0.92))
                    .child(folder),
            )
            .children(problems)
            .children(saving)
            .when(ready && conflict, |header| {
                header.child(
                    self.code_tool("code-reload", "icons/refresh.svg", tr("Reload"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(view) = this.code_views.get(&id) {
                                view.editor.update(cx, |editor, cx| editor.reload(cx));
                            }
                        })),
                )
            })
            .when(ready && (dirty || conflict), |header| {
                header.child(
                    self.code_tool("code-save", "icons/check.svg", tr("Save"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(view) = this.code_views.get(&id) {
                                view.editor.update(cx, |editor, cx| editor.save(cx));
                            }
                        })),
                )
            })
            .child(div().flex_none().w(px(1.)).h(px(16.)).bg(rgb(theme.active)))
            .when(markdown, |header| {
                header.child(
                    self.code_tool(
                        "code-markdown-toggle",
                        "icons/globe.svg",
                        if view.markdown.on {
                            tr("Hide Preview")
                        } else {
                            tr("Preview")
                        },
                        view.markdown.on,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.toggle_markdown_preview(id, cx)),
                    ),
                )
            })
            .when(ready, |header| {
                header.child(
                    self.code_tool(
                        "code-explain",
                        "icons/agent-claude.svg",
                        tr("Explain with AI"),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.explain_code(id, cx))),
                )
            })
            .when(ready, |header| {
                header.child(
                    self.code_tool(
                        "code-blame-toggle",
                        "icons/user.svg",
                        if blame_on {
                            tr("Hide Blame")
                        } else {
                            tr("Blame")
                        },
                        blame_on,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(view) = this.code_views.get(&id) {
                            view.editor.update(cx, |editor, cx| editor.toggle_blame(cx));
                        }
                    })),
                )
            })
            .child(
                self.code_tool(
                    "code-outline-toggle",
                    "icons/panel-right.svg",
                    if view.outline {
                        tr("Hide Outline")
                    } else {
                        tr("Outline")
                    },
                    view.outline,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(view) = this.code_views.get_mut(&id) {
                        view.outline = !view.outline;
                        cx.notify();
                    }
                })),
            )
            .child(
                self.code_tool(
                    "code-open-editor",
                    "icons/terminal.svg",
                    tr("Open in Editor"),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_code_view_in_editor(id, cx))),
            )
    }

    /// Asks the helper about the tab's selection, else its whole file. A
    /// selection keeps what is sent to the part being asked about.
    pub(crate) fn explain_code(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(view) = self.code_views.get(&id) else {
            return;
        };
        let editor = view.editor.read(cx);
        let text = match editor.selected() {
            "" => editor.text(),
            selected => selected,
        };
        // No more is sent than the helper takes; a huge file is not copied.
        let text = text[..text.floor_char_boundary(crate::assist::MAX_INPUT)].to_owned();
        let subject = crate::window::explain::Subject::Code(editor.name().to_owned());
        self.ask_assistant(subject, text, false, cx);
    }

    /// The status bar under the text.
    pub(super) fn code_status_bar(
        &self,
        id: TabId,
        view: &CodeView,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let editor = view.editor.read(cx);
        if editor.state != State::Ready {
            return None;
        }
        let status = editor.status();
        let theme = &self.theme;
        let item = |selector: &'static str, text: String| {
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .flex_none()
                .px(px(6.))
                .h_full()
                .flex()
                .items_center()
                .rounded(px(crate::config::corners::small()))
                .child(text)
        };
        let position = match (status.selected, status.carets) {
            (_, carets) if carets > 0 => trf("{} carets", &[&(carets + 1)]),
            (0, _) => trf("Ln {}, Col {}", &[&status.line, &status.column]),
            (selected, _) => trf(
                "Ln {}, Col {} ({} selected)",
                &[&status.line, &status.column, &selected],
            ),
        };
        let indent = match status.indent {
            (width, true) => trf("Spaces: {}", &[&width]),
            (_, false) => tr("Tabs").to_owned(),
        };
        let server_colour = match status.served {
            true => theme.ink(theme.palette[2]),
            false => theme.muted,
        };
        Some(
            div()
                .debug_selector(|| "code-status-bar".into())
                .flex_none()
                .h(px(STATUS_HEIGHT))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(2.))
                .border_t_1()
                .border_color(rgb(theme.active))
                .bg(self.fill().ground())
                .text_color(rgb(theme.muted))
                .text_size(px(self.config.ui.size * 0.9))
                .child(item("code-status-position", position).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if let Some(view) = this.code_views.get(&id) {
                            let editor = view.editor.clone();
                            editor.update(cx, |editor, cx| editor.open_go_to_line(window, cx));
                        }
                    },
                )))
                .child(div().flex_1())
                .when(status.zoom != 0., |bar| {
                    let size = editor.font_size();
                    let percent = (size / (size - status.zoom) * 100.).round();
                    bar.child(item("code-status-zoom", format!("{percent}%")))
                })
                .child(
                    item(
                        "code-status-wrap",
                        if status.wrap {
                            tr("Wrap")
                        } else {
                            tr("No Wrap")
                        }
                        .to_owned(),
                    )
                    .cursor_pointer()
                    .hover(|item| item.bg(rgb(theme.active)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(view) = this.code_views.get(&id) {
                            view.editor.update(cx, |editor, cx| editor.toggle_wrap(cx));
                        }
                    })),
                )
                .child(item("code-status-indent", indent))
                .child(item(
                    "code-status-ending",
                    if status.crlf { "CRLF" } else { "LF" }.to_owned(),
                ))
                .child(item("code-status-encoding", "UTF-8".to_owned()))
                .children(
                    status
                        .language
                        .map(|language| item("code-status-language", language.to_owned())),
                )
                .child(
                    div()
                        .debug_selector(|| "code-status-server".into())
                        .flex_none()
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(div().size(px(6.)).rounded_full().bg(rgb(server_colour)))
                        .child(match status.served {
                            true => tr("Language server"),
                            false => tr("No language server"),
                        }),
                ),
        )
    }
}
