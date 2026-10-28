//! Blame in the editor: turned on from the tab's header, it reads the file's
//! blame in the background and the gutter writes each run of lines' commit
//! date and author left of the numbers; the caret's line says its commit in
//! full under the text, and a click on an annotation asks the window to
//! show that commit. The blame is of the file on disk, so it shows only
//! while the text is unchanged since that file was read.
use super::{CodeEditor, Stamp, State};
use crate::code_view::blame::{self, Blame, Commit};
use gpui::{prelude::*, *};
use std::sync::Arc;

/// The window should show this commit, which a click on its annotation
/// asked for.
pub(crate) struct OpenCommit {
    pub(crate) hash: String,
}

impl EventEmitter<OpenCommit> for CodeEditor {}

/// Blame, while it is on.
#[derive(Default)]
pub(super) enum Annotations {
    #[default]
    Off,
    Reading,
    /// The blame, and the file it is of.
    Ready(Arc<Blame>, Option<Stamp>),
    Failed(String),
}

/// Characters an annotation takes: a date, then as much of the author.
pub(super) const WIDTH_CHARS: usize = 22;

/// What a line's annotation says: its commit's date and author, or that it
/// is not committed yet.
pub(super) fn label(commit: &Commit) -> String {
    let text = match commit.uncommitted() {
        true => crate::i18n::tr("Not committed").to_owned(),
        false => {
            let day = chrono::DateTime::from_timestamp(commit.time, 0)
                .map(|at| at.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            format!("{day} {}", commit.author)
        }
    };
    text.chars().take(WIDTH_CHARS).collect()
}

impl CodeEditor {
    pub(crate) fn blame_on(&self) -> bool {
        !matches!(self.annotations, Annotations::Off)
    }

    /// Turns blame on, reading it, or off.
    pub(crate) fn toggle_blame(&mut self, cx: &mut Context<Self>) {
        self.annotations = match self.annotations {
            Annotations::Off => Annotations::Reading,
            _ => Annotations::Off,
        };
        if self.blame_on() {
            self.read_blame(cx);
        }
        cx.notify();
    }

    /// The blame to draw: on, read for the file as it is now, and the text
    /// not edited since.
    pub(crate) fn shown_blame(&self) -> Option<&Blame> {
        match &self.annotations {
            Annotations::Ready(blame, stamp)
                if *stamp == self.stamp
                    && self.state == State::Ready
                    && !self.buffer.is_dirty()
                    // A final newline ends the last line Git counts.
                    && self.buffer.line_count().abs_diff(blame.len()) <= 1 =>
            {
                Some(blame)
            }
            _ => None,
        }
    }

    /// Reads the blame again when the file on disk moved since; the watch
    /// calls this.
    pub(super) fn refresh_blame(&mut self, cx: &mut Context<Self>) {
        if let Annotations::Ready(_, stamp) = &self.annotations
            && *stamp != self.stamp
            && self.state == State::Ready
            && !self.buffer.is_dirty()
        {
            self.read_blame(cx);
        }
    }

    fn read_blame(&mut self, cx: &mut Context<Self>) {
        if self.buffer.line_count() > blame::MAX_LINES {
            self.annotations =
                Annotations::Failed(crate::i18n::tr("Too many lines to blame").to_owned());
            return;
        }
        let path = self.path.clone();
        let stamp = self.stamp;
        let read = cx
            .background_executor()
            .spawn(async move { blame::read(&path) });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                // Turned off meanwhile.
                if !this.blame_on() {
                    return;
                }
                this.annotations = match read {
                    Ok(blame) => Annotations::Ready(Arc::new(blame), stamp),
                    Err(error) => {
                        tracing::debug!(%error, "No blame for the file");
                        Annotations::Failed(
                            crate::i18n::tr("Git has no history for this file").to_owned(),
                        )
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks the window to show the commit of 0-based line `row`.
    pub(super) fn open_blamed(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(commit) = self.shown_blame().and_then(|blame| blame.line(row)) else {
            return;
        };
        if commit.uncommitted() {
            return;
        }
        let hash = commit.hash.clone();
        cx.emit(OpenCommit { hash });
    }

    /// The caret line's commit in full, or why there is no blame, under the
    /// text while blame is on.
    pub(super) fn render_blame(&self) -> Option<Div> {
        let theme = &self.theme;
        let text = match &self.annotations {
            Annotations::Off => return None,
            Annotations::Reading => crate::i18n::tr("Reading blame\u{2026}").to_owned(),
            Annotations::Failed(error) => error.clone(),
            Annotations::Ready(..) => match self.shown_blame() {
                None => crate::i18n::tr("Save to see the blame of the edited text").to_owned(),
                Some(blame) => {
                    let row = self.buffer.row_of(self.buffer.cursor);
                    let commit = blame.line(row)?;
                    match commit.uncommitted() {
                        true => crate::i18n::tr("Not committed yet").to_owned(),
                        false => format!(
                            "{} \u{b7} {} \u{b7} {} \u{b7} {}",
                            commit.short(),
                            commit.author,
                            crate::checkpoint::age(commit.time, chrono::Utc::now().timestamp()),
                            commit.summary
                        ),
                    }
                }
            },
        };
        Some(
            div()
                .debug_selector(|| "code-blame".into())
                .flex_none()
                .px(px(10.))
                .py(px(4.))
                .border_t_1()
                .border_color(rgb(theme.active))
                .bg(rgb(theme.surface))
                .text_color(rgb(theme.muted))
                .truncate()
                .child(text),
        )
    }
}
