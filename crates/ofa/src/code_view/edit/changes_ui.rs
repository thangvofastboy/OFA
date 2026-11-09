//! The gutter's change marks: a bar beside each line added or changed
//! since the last commit, and a mark where lines were deleted, kept up to
//! date as the text is edited. A click on a mark shows the committed lines
//! it replaced, with a button that puts them back, as one undo step.
use super::CodeEditor;
use crate::code_view::changes::{self, Hunk, Mark};
use crate::fonts::StyledFont;
use gpui::{prelude::*, *};
use std::{sync::Arc, time::Duration};

/// How long typing pauses before the marks are worked out again.
const PAUSE: Duration = Duration::from_millis(250);
/// Committed lines a hunk's card shows at most.
const SHOWN_LINES: usize = 30;

/// What the marks are worked out from, and the marks themselves.
#[derive(Default)]
pub(super) struct Changes {
    /// The file as its last commit has it; `None` while unread, or when it
    /// is in no commit.
    base: Option<Arc<String>>,
    pub(super) hunks: Arc<Vec<Hunk>>,
    /// The hunk whose card is open, and where.
    open: Option<(usize, Point<Pixels>)>,
    task: Option<Task<()>>,
}

impl CodeEditor {
    /// Reads the committed text again, then the marks; after a read or a
    /// save, since a commit may have come between.
    pub(super) fn refresh_base(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let read = cx
            .background_executor()
            .spawn(async move { changes::committed(&path) });
        cx.spawn(async move |this, cx| {
            let base = read.await;
            let _ = this.update(cx, |this, cx| {
                this.changes.base = base.map(Arc::new);
                this.compare_soon(Duration::ZERO, cx);
            });
        })
        .detach();
    }

    /// Works the marks out again once typing pauses.
    pub(super) fn compare_soon(&mut self, pause: Duration, cx: &mut Context<Self>) {
        let Some(base) = self.changes.base.clone() else {
            self.changes.hunks = Arc::default();
            return;
        };
        let background = cx.background_executor().clone();
        self.changes.task = Some(cx.spawn(async move |this, cx| {
            background.timer(pause).await;
            // Copied once the pause is over, not on every keystroke.
            let Ok(text) = this.update(cx, |this, _| this.buffer.text().to_owned()) else {
                return;
            };
            let found = background
                .spawn(async move { changes::hunks(&base, &text) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.changes.hunks = Arc::new(found.unwrap_or_default());
                this.changes.task = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn compare_after_edit(&mut self, cx: &mut Context<Self>) {
        if self.changes.base.is_some() {
            self.compare_soon(PAUSE, cx);
        }
    }

    /// The mark of 0-based line `line`.
    pub(super) fn change_mark(&self, line: usize) -> Option<Mark> {
        self.changes
            .hunks
            .iter()
            .find(|hunk| hunk.marks(line))
            .map(Hunk::mark)
    }

    /// The marks, for tests.
    #[cfg(test)]
    pub(crate) fn change_hunks(&self) -> Vec<Hunk> {
        self.changes.hunks.to_vec()
    }

    /// Opens the card of the hunk marking `line`, at `position`.
    pub(super) fn open_hunk(
        &mut self,
        line: usize,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.changes.open = self
            .changes
            .hunks
            .iter()
            .position(|hunk| hunk.marks(line))
            .map(|index| (index, position));
        cx.notify();
    }

    /// Puts the committed lines of hunk `index` back in place of the text
    /// now there.
    pub(crate) fn revert_hunk(&mut self, index: usize, cx: &mut Context<Self>) {
        self.changes.open = None;
        let (Some(hunk), Some(base)) = (
            self.changes.hunks.get(index).cloned(),
            self.changes.base.clone(),
        ) else {
            return;
        };
        let old = changes::old_text(&base, &hunk.old);
        let lines = self.buffer.line_count();
        let (range, text) = if hunk.new.is_empty() {
            // Deleted lines go back before the line they were above.
            let at = self.buffer.line_range(hunk.new.start.min(lines)).start;
            (at..at, format!("{old}\n"))
        } else {
            let start = self.buffer.line_range(hunk.new.start).start;
            let last = self.buffer.line_range(hunk.new.end - 1).end;
            match hunk.old.is_empty() {
                // Added lines go, with the line break after them.
                true => (
                    start..(last + 1).min(self.buffer.text().len()),
                    String::new(),
                ),
                false => (start..last, old),
            }
        };
        self.buffer.clear_carets();
        self.buffer.replace(range, &text);
        self.edited(cx);
    }

    /// The card of the open hunk: the committed lines it replaced.
    pub(super) fn render_hunk(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (index, position) = self.changes.open?;
        let hunk = self.changes.hunks.get(index)?;
        let base = self.changes.base.as_ref()?;
        let theme = &self.theme;
        let removed = rgba((theme.palette[1] << 8) | 0x30);
        let (foreground, surface) = (theme.foreground, theme.surface);
        let old = changes::old_text(base, &hunk.old);
        let shown: Vec<&str> = match hunk.old.is_empty() {
            true => Vec::new(),
            false => old.split('\n').take(SHOWN_LINES).collect(),
        };
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px_2()
                .rounded(px(crate::config::corners::small()))
                .cursor_pointer()
                .hover(|button| button.bg(rgb(theme.active)))
                .child(label)
        };
        Some(deferred(
            anchored()
                .position(position + point(px(10.), px(4.)))
                .snap_to_window()
                .child(
                    crate::popup_style::popup(
                        div()
                            .debug_selector(|| "code-hunk".into())
                            .min_w(px(260.))
                            .max_w(px(640.))
                            .p(px(6.))
                            .flex()
                            .flex_col()
                            .gap(px(4.)),
                        theme,
                    )
                    .text_color(rgb(theme.foreground))
                    .text_font(&self.font)
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.changes.open = None;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .when(shown.is_empty(), |lines| {
                                lines.child(
                                    div()
                                        .text_color(rgb(theme.muted))
                                        .child(crate::i18n::tr("Added since the last commit")),
                                )
                            })
                            .children(
                                shown.into_iter().map(|line| {
                                    div().bg(removed).px_1().child(format!("- {line}"))
                                }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                button("code-hunk-revert", crate::i18n::tr("Revert")).on_click(
                                    cx.listener(move |this, _, _, cx| this.revert_hunk(index, cx)),
                                ),
                            )
                            .child(
                                div()
                                    .id("code-hunk-close")
                                    .debug_selector(|| "code-hunk-close".into())
                                    .ml_auto()
                                    .size(px(18.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(crate::config::corners::small()))
                                    .cursor_pointer()
                                    .hover(|button| button.bg(rgb(theme.active)))
                                    .child(svg().path("icons/close.svg").size(px(12.)).text_color(
                                        rgb(crate::icons::tint_for("icons/close.svg", theme.muted)),
                                    ))
                                    .tooltip(move |_, cx| {
                                        cx.new(|_| crate::usage::Hint {
                                            text: crate::i18n::tr("Close").into(),
                                            foreground,
                                            surface,
                                        })
                                        .into()
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.changes.open = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
                ),
        ))
    }
}
