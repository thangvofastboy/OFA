//! The commit that last changed a tree row's file or folder, shown in the
//! row's tooltip as blame for the file as a whole. Read with `git log` in
//! the background when the pointer first reaches the row, and kept until
//! the tree is read again, so a hover never waits on Git; the tooltip says
//! it is reading until the answer lands.
use crate::{HerdrWindow, i18n::tr};
use gpui::{prelude::*, *};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

/// Paths remembered at most; the cache starts over past it.
const MAX_PATHS: usize = 512;
const TIMEOUT: Duration = Duration::from_secs(10);
/// Separates the fields Git prints; no name or subject holds it.
const FIELD: char = '\u{1f}';

/// The last commit of a path, as its tooltip says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Last {
    Reading,
    /// Git has no commit for it: new, or untracked.
    None,
    Commit {
        short: String,
        author: String,
        time: i64,
        subject: String,
    },
}

/// Each hovered path's last commit, shared with the tooltips that read it.
#[derive(Clone, Default)]
pub(super) struct LastCommits(Rc<RefCell<HashMap<String, Last>>>);

impl LastCommits {
    pub(super) fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    fn get(&self, path: &str) -> Option<Last> {
        self.0.borrow().get(path).cloned()
    }

    #[cfg(test)]
    pub(crate) fn peek(&self, path: &str) -> Option<Last> {
        self.get(path)
    }
}

/// What `git log -1` printed in the format [`read`] asks for.
pub(crate) fn parse(text: &str) -> Last {
    let mut fields = text.trim_end().splitn(4, FIELD);
    let clean = |text: &str| -> String {
        text.chars()
            .filter(|&c| !crate::notifications::unsafe_char(c))
            .collect()
    };
    match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (Some(short), Some(author), Some(time), Some(subject)) if !short.is_empty() => {
            Last::Commit {
                short: clean(short),
                author: clean(author),
                time: time.parse().unwrap_or(0),
                subject: clean(subject),
            }
        }
        _ => Last::None,
    }
}

/// The commit that last changed `path`, relative to the checkout at `root`.
/// Blocking: it runs Git.
pub(crate) fn read(root: &Path, path: &str) -> Last {
    let Some(checkout) = root.to_str() else {
        return Last::None;
    };
    let format = format!("--format=%h{FIELD}%an{FIELD}%at{FIELD}%s");
    let literal = format!(":(top,literal){path}");
    crate::git::git(
        checkout,
        &[
            "log",
            "--max-count=1",
            "--no-color",
            &format,
            "--",
            &literal,
        ],
        "read a file's last commit",
        Instant::now() + TIMEOUT,
        &|| false,
    )
    .map_or(Last::None, |text| parse(&text))
}

/// What the tooltip says of `last`.
pub(crate) fn describe(last: &Last, now: i64) -> String {
    match last {
        Last::Reading => tr("Reading Git\u{2026}").to_owned(),
        Last::None => tr("Not committed yet").to_owned(),
        Last::Commit {
            short,
            author,
            time,
            subject,
        } => format!(
            "{short} \u{b7} {author}, {} \u{b7} {subject}",
            crate::checkpoint::age(*time, now)
        ),
    }
}

impl HerdrWindow {
    /// The pointer reached `path`'s row: its last commit is read unless it
    /// is known.
    pub(super) fn want_last_commit(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(root) = self.ide.root.clone() else {
            return;
        };
        let commits = self.ide.last_commits.clone();
        {
            let mut known = commits.0.borrow_mut();
            if known.contains_key(path) {
                return;
            }
            if known.len() >= MAX_PATHS {
                known.clear();
            }
            known.insert(path.to_owned(), Last::Reading);
        }
        let asked = path.to_owned();
        let read = cx
            .background_executor()
            .spawn(async move { read(&root, &asked) });
        let path = path.to_owned();
        cx.spawn(async move |_, _| {
            let last = read.await;
            commits.0.borrow_mut().insert(path, last);
        })
        .detach();
    }

    /// The row's tooltip: its path's last commit as known when it shows.
    pub(super) fn last_commit_hint(
        &self,
        path: &str,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let (foreground, surface) = (self.theme.foreground, self.theme.surface);
        let commits = self.ide.last_commits.clone();
        let path = path.to_owned();
        move |_, cx| {
            let last = commits.get(&path).unwrap_or(Last::Reading);
            let text = describe(&last, chrono::Utc::now().timestamp());
            cx.new(|_| crate::usage::Hint {
                text: text.into(),
                foreground,
                surface,
            })
            .into()
        }
    }
}
