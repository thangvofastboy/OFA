//! What a code tab shows beside or instead of its text: an image file as
//! the picture it holds, and a Markdown file rendered beside its text when
//! Preview is on, as the chat draws replies. The Markdown is parsed off
//! the UI thread whenever the text changes, so drawing only reads lines
//! already prepared.
use super::CodeView;
use crate::{HerdrWindow, browser::TabId, release_notes::Line};
use gpui::{prelude::*, *};
use std::{path::Path, rc::Rc};

/// Markdown read for the preview at most.
const MAX_MARKDOWN: usize = 512 << 10;
/// How long the preview waits after an edit before parsing again.
const PARSE_DELAY: std::time::Duration = std::time::Duration::from_millis(150);

/// Whether `path` names a picture the preview draws.
pub(crate) fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| {
            matches!(
                extension.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "svg"
            )
        })
}

pub(crate) fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| matches!(extension.as_str(), "md" | "markdown" | "mdx"))
}

/// A Markdown file's preview: whether it shows, and its lines once parsed
/// from the text they were parsed from.
#[derive(Default)]
pub(crate) struct Markdown {
    pub(crate) on: bool,
    /// The editor revision the lines were parsed from, and the lines.
    lines: Option<(u64, Rc<[Line]>)>,
    /// The parse under way; a newer edit replaces it, dropping the old one.
    parsing: Option<Task<()>>,
}

impl CodeView {
    pub(crate) fn markdown_lines(&self) -> Option<&Rc<[Line]>> {
        self.markdown.lines.as_ref().map(|(_, lines)| lines)
    }
}

impl HerdrWindow {
    /// Turns tab `id`'s Markdown preview on or off.
    pub(crate) fn toggle_markdown_preview(&mut self, id: TabId, cx: &mut Context<Self>) {
        if let Some(view) = self.code_views.get_mut(&id) {
            view.markdown.on = !view.markdown.on;
        }
        self.prepare_markdown(id, cx);
        cx.notify();
    }

    /// Parses tab `id`'s text for its preview in the background, unless
    /// the preview is off or already shows this text.
    pub(crate) fn prepare_markdown(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(view) = self.code_views.get(&id) else {
            return;
        };
        let editor = view.editor.read(cx);
        let revision = editor.revision();
        let parsed = view.markdown.lines.as_ref().map(|(revision, _)| *revision);
        if !view.markdown.on || parsed == Some(revision) {
            return;
        }
        let mut text = editor.text().to_owned();
        let mut end = text.len().min(MAX_MARKDOWN);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        // Turned on, the preview shows at once; while typing, a burst of
        // edits parses once, after the burst.
        let delay = match view.markdown.lines {
            Some(_) => PARSE_DELAY,
            None => std::time::Duration::ZERO,
        };
        let task = cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let lines = cx
                .background_executor()
                .spawn(async move { crate::release_notes::parse(&text) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(view) = this.code_views.get_mut(&id) else {
                    return;
                };
                // A parse of older text never replaces a newer one.
                if view.editor.read(cx).revision() == revision {
                    view.markdown.lines = Some((revision, lines.into()));
                    cx.notify();
                }
            });
        });
        if let Some(view) = self.code_views.get_mut(&id) {
            view.markdown.parsing = Some(task);
        }
    }

    /// The picture an image tab shows, fitted to the tab.
    pub(super) fn image_preview(&self, path: &Path) -> Div {
        let theme = &self.theme;
        div()
            .debug_selector(|| "code-image".into())
            .flex_1()
            .min_h_0()
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(theme.background))
            .child(
                img(path.to_owned())
                    .max_w_full()
                    .max_h_full()
                    .object_fit(ObjectFit::Contain)
                    .with_fallback({
                        let muted = theme.muted;
                        move || {
                            div()
                                .text_color(rgb(muted))
                                .child(crate::i18n::tr("This image could not be shown"))
                                .into_any_element()
                        }
                    }),
            )
    }

    /// The Markdown preview beside the text.
    pub(super) fn markdown_preview(&self, view: &CodeView) -> Option<Stateful<Div>> {
        if !view.markdown.on {
            return None;
        }
        let theme = &self.theme;
        let lines = view
            .markdown_lines()
            .cloned()
            .unwrap_or_else(|| Rc::from([]));
        Some(
            div()
                .id("code-markdown")
                .debug_selector(|| "code-markdown".into())
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .p(px(16.))
                .border_l_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.background))
                .text_color(rgb(theme.foreground))
                .child(crate::release_notes::render(
                    "code-markdown",
                    &lines,
                    theme,
                    &self.config.terminal,
                )),
        )
    }
}
