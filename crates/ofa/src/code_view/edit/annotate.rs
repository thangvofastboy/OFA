//! Blame in the editor, read in the background while either view of it is
//! on. Inline blame, on unless `[code] inline_blame` is off, writes the
//! caret line's author, age and commit after its text, as GitLens does.
//! Gutter blame, turned on from the tab's header, writes each run of
//! lines' commit date and author left of the numbers and the caret line's
//! commit in full under the text; a click on an annotation asks the window
//! to show that commit. The blame is of the file on disk, so it shows only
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

/// The file's blame, as far as it was read.
#[derive(Default)]
enum Annotations {
    #[default]
    Unread,
    Reading,
    /// The blame, and the file it is of.
    Ready(Arc<Blame>, Option<Stamp>),
    Failed(String),
}

/// Which views of the blame are on, and the blame they draw from.
#[derive(Default)]
pub(super) struct Blaming {
    read: Annotations,
    /// The gutter's annotations, turned on from the header.
    gutter: bool,
    /// The caret line's commit after its text.
    inline: bool,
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

/// What inline blame says of `commit`: who, how long ago, and why.
pub(super) fn inline_label(commit: &Commit, now: i64) -> String {
    match commit.uncommitted() {
        true => crate::i18n::tr("Not committed yet").to_owned(),
        false => format!(
            "{}, {} \u{b7} {}",
            commit.author,
            crate::checkpoint::age(commit.time, now),
            commit.summary
        ),
    }
}

impl CodeEditor {
    /// Whether the gutter's blame is on.
    pub(crate) fn blame_on(&self) -> bool {
        self.blaming.gutter
    }

    /// Turns the gutter's blame on or off.
    pub(crate) fn toggle_blame(&mut self, cx: &mut Context<Self>) {
        self.blaming.gutter = !self.blaming.gutter;
        self.want_blame(cx);
        cx.notify();
    }

    /// Turns the gutter's blame on, if it is off.
    pub(crate) fn show_blame(&mut self, cx: &mut Context<Self>) {
        if !self.blaming.gutter {
            self.toggle_blame(cx);
        }
    }

    /// Follows `[code] inline_blame`.
    pub(crate) fn set_inline_blame(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.blaming.inline != on {
            self.blaming.inline = on;
            self.want_blame(cx);
        }
    }

    /// Reads the blame when a view wants it and none is read, and forgets
    /// it when none does.
    fn want_blame(&mut self, cx: &mut Context<Self>) {
        let blaming = &mut self.blaming;
        if !blaming.gutter && !blaming.inline {
            blaming.read = Annotations::Unread;
        } else if matches!(blaming.read, Annotations::Unread) {
            self.read_blame(cx);
        }
    }

    /// The blame to draw: read for the file as it is now, and the text not
    /// edited since.
    pub(crate) fn shown_blame(&self) -> Option<&Blame> {
        match &self.blaming.read {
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

    /// The gutter's blame, while it is on and shows.
    pub(super) fn gutter_blame(&self) -> Option<&Blame> {
        self.shown_blame().filter(|_| self.blaming.gutter)
    }

    /// What inline blame writes after the caret's line, while it is on and
    /// the blame shows.
    pub(crate) fn inline_blame(&self) -> Option<String> {
        let blame = self.shown_blame().filter(|_| self.blaming.inline)?;
        let commit = blame.line(self.buffer.row_of(self.buffer.cursor))?;
        Some(inline_label(commit, chrono::Utc::now().timestamp()))
    }

    /// Reads the blame when a view wants it and the file on disk moved
    /// since, or none was read while the file was loading; the watch calls
    /// this.
    pub(super) fn refresh_blame(&mut self, cx: &mut Context<Self>) {
        let stale = match &self.blaming.read {
            Annotations::Unread => true,
            Annotations::Ready(_, stamp) => *stamp != self.stamp,
            Annotations::Reading | Annotations::Failed(_) => false,
        };
        if stale && (self.blaming.gutter || self.blaming.inline) && !self.buffer.is_dirty() {
            self.read_blame(cx);
        }
    }

    fn read_blame(&mut self, cx: &mut Context<Self>) {
        // The watch asks again once the file is read.
        if self.state != State::Ready {
            return;
        }
        if self.buffer.line_count() > blame::MAX_LINES {
            self.blaming.read =
                Annotations::Failed(crate::i18n::tr("Too many lines to blame").to_owned());
            return;
        }
        self.blaming.read = Annotations::Reading;
        let path = self.path.clone();
        let stamp = self.stamp;
        let read = cx
            .background_executor()
            .spawn(async move { blame::read(&path) });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                // Turned off meanwhile.
                if !matches!(this.blaming.read, Annotations::Reading) {
                    return;
                }
                this.blaming.read = match read {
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
        if !self.blaming.gutter {
            return None;
        }
        let text = match &self.blaming.read {
            Annotations::Unread | Annotations::Reading => {
                crate::i18n::tr("Reading blame\u{2026}").to_owned()
            }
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
