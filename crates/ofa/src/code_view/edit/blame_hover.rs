//! A commit's details on hover over its blame: a gutter annotation or the
//! caret line's inline blame shows, after a short pause, a card with the
//! commit's hash, author and address, date, and whole message. The message
//! is read in the background the first time a commit is hovered and kept
//! for the editor's life, a bounded number of commits at once.
use super::CodeEditor;
use crate::code_view::blame::{self, Commit};
use gpui::{prelude::*, *};
use std::{collections::HashMap, time::Duration};

/// How long the pointer rests on blame before its card shows.
const DELAY: Duration = Duration::from_millis(350);
/// Commit messages kept at most.
const MAX_MESSAGES: usize = 64;
const CARD_WIDTH: f32 = 420.;

/// What the pointer rests on.
pub(super) struct Hover {
    /// The 0-based line whose commit the card is about.
    row: usize,
    position: Point<Pixels>,
    /// The pause is over, so the card shows.
    shown: bool,
    _wait: Task<()>,
}

/// Commit messages read so far, by hash; `None` while one is read.
#[derive(Default)]
pub(super) struct Messages(HashMap<String, Option<String>>);

impl CodeEditor {
    /// The line whose blame is under `position`: a gutter annotation's run,
    /// or the caret's line when the pointer is on its inline blame.
    fn blame_under(&self, position: Point<Pixels>) -> Option<usize> {
        let text = self.painted.bounds?;
        let height = self.painted.line_height.max(px(1.));
        let row = ((position.y - text.top() + self.scroll.y) / height).floor();
        if row < 0. || position.y < text.top() || position.y > text.bottom() {
            return None;
        }
        let row = row as usize;
        if self
            .painted
            .blame_right
            .is_some_and(|right| position.x < right)
        {
            return self
                .gutter_blame()
                .and_then(|blame| blame.line(row))
                .map(|_| row);
        }
        self.painted
            .inline_at
            .filter(|bounds| bounds.contains(&position))
            .map(|_| self.buffer.row_of(self.buffer.cursor))
    }

    /// Follows the pointer: rests on blame start the card's pause, and
    /// anything else ends the card.
    pub(super) fn hover_blame(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(row) = self.blame_under(position) else {
            self.end_blame_hover(cx);
            return;
        };
        if let Some(hover) = &mut self.blame_hover
            && hover.row == row
        {
            if !hover.shown {
                hover.position = position;
            }
            return;
        }
        let wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(hover) = &mut this.blame_hover {
                    hover.shown = true;
                    let row = hover.row;
                    this.read_message(row, cx);
                    cx.notify();
                }
            });
        });
        self.blame_hover = Some(Hover {
            row,
            position,
            shown: false,
            _wait: wait,
        });
        cx.notify();
    }

    pub(super) fn end_blame_hover(&mut self, cx: &mut Context<Self>) {
        if self.blame_hover.take().is_some() {
            cx.notify();
        }
    }

    /// Reads the message of line `row`'s commit unless it is known.
    fn read_message(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(commit) = self.shown_blame().and_then(|blame| blame.line(row)) else {
            return;
        };
        if commit.uncommitted() || self.messages.0.contains_key(&commit.hash) {
            return;
        }
        let hash = commit.hash.clone();
        if self.messages.0.len() >= MAX_MESSAGES {
            self.messages.0.clear();
        }
        self.messages.0.insert(hash.clone(), None);
        let path = self.path.clone();
        let asked = hash.clone();
        let read = cx
            .background_executor()
            .spawn(async move { blame::message(&path, &asked) });
        cx.spawn(async move |this, cx| {
            let message = read.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.messages.0.insert(hash, Some(message));
                cx.notify();
            });
        })
        .detach();
    }

    /// The hovered commit's address and message as read, for tests.
    #[cfg(test)]
    pub(crate) fn hovered_commit(&self) -> Option<(String, Option<String>)> {
        let hover = self.blame_hover.as_ref().filter(|hover| hover.shown)?;
        let commit = self.shown_blame()?.line(hover.row)?;
        let message = self.messages.0.get(&commit.hash).cloned().flatten();
        Some((commit.mail.clone(), message))
    }

    /// The card, at the pointer, once its pause is over.
    pub(super) fn render_blame_hover(&self) -> Option<impl IntoElement> {
        let hover = self.blame_hover.as_ref().filter(|hover| hover.shown)?;
        let commit = self.shown_blame()?.line(hover.row)?;
        let theme = &self.theme;
        let card = div()
            .debug_selector(|| "code-blame-hover".into())
            .w(px(CARD_WIDTH))
            .max_h(px(320.))
            .overflow_hidden()
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(crate::config::corners::CONTROL))
            .border_1()
            .border_color(rgb(theme.active))
            .bg(rgb(theme.surface))
            .text_color(rgb(theme.foreground))
            .shadow_lg();
        let card = match commit.uncommitted() {
            true => card.child(crate::i18n::tr("Not committed yet")),
            false => card.children(self.commit_details(commit)),
        };
        Some(deferred(
            anchored()
                .position(hover.position + point(px(12.), px(16.)))
                .snap_to_window()
                .child(card),
        ))
    }

    fn commit_details(&self, commit: &Commit) -> Vec<Div> {
        let theme = &self.theme;
        let muted = rgb(theme.muted);
        let when = chrono::DateTime::from_timestamp(commit.time, 0)
            .map(|at| {
                at.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let age = crate::checkpoint::age(commit.time, chrono::Utc::now().timestamp());
        let author = match commit.mail.is_empty() {
            true => commit.author.clone(),
            false => format!("{} <{}>", commit.author, commit.mail),
        };
        let message = match self.messages.0.get(&commit.hash) {
            Some(Some(message)) if !message.is_empty() => message.clone(),
            _ => commit.summary.clone(),
        };
        vec![
            div()
                .flex()
                .gap(px(8.))
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(theme.ink(theme.palette[4])))
                        .child(commit.short().to_owned()),
                )
                .child(div().flex_1().min_w_0().truncate().child(author)),
            div()
                .text_color(muted)
                .child(format!("{when} \u{b7} {age}")),
            div()
                .debug_selector(|| "code-blame-hover-message".into())
                .whitespace_normal()
                .children(
                    message
                        .lines()
                        .map(|line| div().min_h(px(4.)).child(line.to_owned())),
                ),
            div()
                .text_color(muted)
                .child(crate::i18n::tr("Click to open the commit in the review")),
        ]
    }
}
