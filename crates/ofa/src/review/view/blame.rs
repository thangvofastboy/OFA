//! Blame in the review: turned on from the header, each line of the diff
//! names the commit it came from, as GitHub's blame does. A removed line is
//! blamed in the revision the diff starts from, an added or unchanged one
//! in the commit it ends at, or the working tree. Each side of a file is
//! read once, in the background, when one of its lines is first drawn; a
//! click on a line's commit shows that commit's own changes, so a line can
//! be followed back through history.
use super::{Review, Scope};
use crate::{
    HerdrWindow,
    browser::TabId,
    code_view::blame::{self, Blame, Commit},
    review::diff::{Kind, Revision},
};
use gpui::{prelude::*, *};
use std::{collections::HashMap, sync::Arc};

/// Which version of a file a line is blamed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Side {
    /// Where the diff starts: removed lines.
    Before,
    /// Where it ends: added and unchanged lines.
    After,
}

#[derive(Debug)]
enum Read {
    Reading,
    Ready(Arc<Blame>),
    /// Git could not blame it, such as a side that has no file.
    Missing,
}

/// The review's blame, while it is on, for the listing it was read for.
#[derive(Debug, Default)]
pub(super) struct Blaming {
    pub(super) on: bool,
    /// The load the blame belongs to; a newer one starts over.
    request: u64,
    files: HashMap<(usize, Side), Read>,
}

/// Characters a line's blame takes at most.
const MAX_CHARS: usize = 24;

/// What a line's blame says: its commit's author and age.
fn label(commit: &Commit, now: i64) -> String {
    let text = match commit.uncommitted() {
        true => crate::i18n::tr("Not committed").to_owned(),
        false => format!(
            "{}, {}",
            commit.author,
            crate::checkpoint::age(commit.time, now)
        ),
    };
    text.chars().take(MAX_CHARS).collect()
}

impl Review {
    /// The blame of `file`'s `side`, when it is read.
    fn blame_of(&self, file: usize, side: Side) -> Option<&Blame> {
        match self.blaming.files.get(&(file, side)) {
            Some(Read::Ready(blame)) if self.blaming.request == self.request => Some(blame),
            _ => None,
        }
    }

    /// The side and 1-based number line `index` of `file` is blamed by.
    fn blamed_line(&self, file: usize, index: usize) -> Option<(Side, u32)> {
        let line = self.loaded()?.diff.files.get(file)?.lines()?.get(index)?;
        match line.kind {
            Kind::Removed => Some((Side::Before, line.old?)),
            Kind::Added | Kind::Context => Some((Side::After, line.new?)),
            Kind::Hunk | Kind::Meta => None,
        }
    }

    /// The commit line `index` of `file` came from, when its side is read.
    pub(super) fn line_commit(&self, file: usize, index: usize) -> Option<&Commit> {
        let (side, number) = self.blamed_line(file, index)?;
        self.blame_of(file, side)?
            .line(usize::try_from(number).ok()?.checked_sub(1)?)
    }
}

impl HerdrWindow {
    /// Turns the review's blame on or off.
    pub(crate) fn toggle_review_blame(&mut self, id: TabId, cx: &mut Context<Self>) {
        if let Some(review) = self.reviews.get_mut(&id) {
            review.blaming.on = !review.blaming.on;
            cx.notify();
        }
    }

    /// Reads the blame of the side line `index` of `file` is on, unless it
    /// is read or being read; the row asks before it is drawn.
    pub(super) fn want_review_blame(
        &mut self,
        id: TabId,
        file: usize,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(review) = self.reviews.get_mut(&id) else {
            return;
        };
        if !review.blaming.on {
            return;
        }
        if review.blaming.request != review.request {
            review.blaming.request = review.request;
            review.blaming.files.clear();
        }
        let Some((side, _)) = review.blamed_line(file, index) else {
            return;
        };
        if review.blaming.files.contains_key(&(file, side)) {
            return;
        }
        let Some(loaded) = review.loaded() else {
            return;
        };
        let Some(entry) = loaded.diff.files.get(file) else {
            return;
        };
        let (before, after) = loaded.source.sides();
        let (revision, path) = match side {
            Side::Before => (Some(before.to_owned()), entry.git_old_path().to_owned()),
            Side::After => (after.map(str::to_owned), entry.git_path().to_owned()),
        };
        let checkout = loaded.source.checkout.clone();
        let request = review.request;
        review.blaming.files.insert((file, side), Read::Reading);
        let read = cx
            .background_executor()
            .spawn(async move { blame::read_at(&checkout, revision.as_deref(), &path) });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                let Some(review) = this.reviews.get_mut(&id) else {
                    return;
                };
                if review.blaming.request != request {
                    return;
                }
                let read = match read {
                    Ok(blame) => Read::Ready(Arc::new(blame)),
                    Err(error) => {
                        tracing::debug!(%error, "No blame for a reviewed file");
                        Read::Missing
                    }
                };
                review.blaming.files.insert((file, side), read);
                cx.notify();
            });
        })
        .detach();
    }

    /// Line `index` of `file`'s commit, at the end of its row, while blame
    /// is on; a click shows that commit.
    pub(super) fn review_line_blame(
        &self,
        id: TabId,
        review: &Review,
        file: usize,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if !review.blaming.on {
            return None;
        }
        let theme = &self.theme;
        let slot = div()
            .id(("review-blame", file * 1_000_000 + index))
            .debug_selector(move || format!("review-blame-{file}-{index}"))
            .flex_none()
            .w(px(170.))
            .px_2()
            .truncate()
            .text_color(rgb(theme.muted));
        let Some(commit) = review.line_commit(file, index) else {
            return Some(slot);
        };
        let now = chrono::Utc::now().timestamp();
        let slot = slot.child(label(commit, now));
        if commit.uncommitted() {
            return Some(slot);
        }
        let (foreground, surface) = (theme.foreground, theme.surface);
        let hint = format!(
            "{} \u{b7} {} \u{b7} {}",
            commit.short(),
            commit.author,
            commit.summary
        );
        let hash = commit.hash.clone();
        let path = review.loaded()?.diff.files.get(file)?.path.clone();
        Some(
            slot.cursor_pointer()
                .hover(|slot| slot.text_color(rgb(theme.foreground)))
                .tooltip(move |_, cx| {
                    cx.new(|_| crate::usage::Hint {
                        text: hint.clone().into(),
                        foreground,
                        surface,
                    })
                    .into()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let Ok(revision) = Revision::parse(&hash) else {
                        return;
                    };
                    if let Some(review) = this.reviews.get_mut(&id) {
                        review.restore = Some(super::Anchor::File { path: path.clone() });
                    }
                    this.set_review_scope(id, Scope::Commit(revision), cx);
                })),
        )
    }
}
