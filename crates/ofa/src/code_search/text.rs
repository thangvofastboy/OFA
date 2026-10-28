//! The picker's Text tab: Find in Files over the index's file list. Each
//! change to the query cancels the search under way and starts another
//! after a short pause, on the background executor, so typing never waits
//! for the disk; the rows are the matching lines, in file order.
use super::{CodeSearch, Mode, rank::within};
use crate::{
    HerdrWindow,
    code_index::Index,
    editor::EditorTarget,
    search_scope::Exclusions,
    text_search::{self, Hit, TextIndex},
};
use gpui::{prelude::*, *};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// How long typing pauses before the files are searched.
const PAUSE: Duration = Duration::from_millis(90);
/// A trigram index older than this is built again on the next search. It
/// stays right meanwhile: files changed since are searched directly.
const TEXT_FRESH: Duration = Duration::from_secs(10 * 60);

impl super::Indexes {
    fn text(&self, root: &std::path::Path) -> Option<(Arc<TextIndex>, Instant)> {
        self.texts
            .iter()
            .find(|(kept, _, _)| kept == root)
            .map(|(_, index, built)| (index.clone(), *built))
    }

    fn insert_text(&mut self, root: std::path::PathBuf, index: Arc<TextIndex>, now: Instant) {
        self.texts.retain(|(kept, _, _)| *kept != root);
        self.texts.insert(0, (root, index, now));
        self.texts.truncate(super::CACHED);
    }
}

/// How the text is matched, as the tab's toggles set it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) case_sensitive: bool,
    pub(crate) whole_word: bool,
    pub(crate) regex: bool,
}

/// One of the toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Toggle {
    Case,
    Word,
    Regex,
}

/// A finished search: its lines, and the files they are in.
#[derive(Default)]
pub(crate) struct Lines {
    pub(crate) hits: Vec<Hit>,
    /// The index the search read, and each searched file's place in it, by
    /// a hit's `file`.
    index: Option<Arc<Index>>,
    files: Vec<usize>,
    pub(crate) searched: usize,
    pub(crate) truncated: bool,
    /// Whether the trigram index narrowed the files read.
    pub(crate) indexed: bool,
    /// The search that found them, for the replace preview.
    pub(crate) regex: Option<regex::bytes::Regex>,
    /// Why the query could not be searched, such as a bad regex.
    pub(crate) error: Option<String>,
}

impl Lines {
    /// Where row `row` opens.
    pub(crate) fn target(&self, row: usize) -> Option<EditorTarget> {
        let hit = self.hits.get(row)?;
        let file = *self.files.get(hit.file)?;
        Some(EditorTarget {
            path: self.index.as_ref()?.path(file)?,
            line: Some(hit.line),
        })
    }

    /// The path of row `row`'s file, relative to the project.
    pub(crate) fn path(&self, row: usize) -> Option<&str> {
        let hit = self.hits.get(row)?;
        let file = *self.files.get(hit.file)?;
        self.index.as_ref()?.files().get(file).map(String::as_str)
    }

    /// How many files the lines are in.
    pub(crate) fn file_count(&self) -> usize {
        let mut files: Vec<usize> = self.hits.iter().map(|hit| hit.file).collect();
        files.dedup();
        files.len()
    }
}

impl CodeSearch {
    /// The Text tab's query, as typed and toggled.
    pub(super) fn text_query(&self) -> text_search::Query {
        text_search::Query {
            text: self.query.clone(),
            case_sensitive: self.options.case_sensitive,
            whole_word: self.options.whole_word,
            regex: self.options.regex,
        }
    }

    /// The rows the open tab lists.
    pub(super) fn row_count(&self) -> usize {
        match self.mode {
            Mode::Text => self.lines.hits.len(),
            _ => self.hits.len(),
        }
    }
}

impl HerdrWindow {
    /// The checkout's trigram index, when one is built; one is started in
    /// the background when there is none or it has aged.
    fn text_index_for(
        &mut self,
        index: &Arc<Index>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<TextIndex>> {
        let root = index.root().to_owned();
        let cached = self.code_indexes.text(&root);
        let stale = cached
            .as_ref()
            .is_none_or(|(_, built)| built.elapsed() >= TEXT_FRESH);
        if stale && self.code_indexes.building.insert(root.clone()) {
            let source = index.clone();
            let build = cx.background_executor().spawn(async move {
                let names: Vec<&str> = source.files().iter().map(String::as_str).collect();
                TextIndex::build(source.root(), &names, &AtomicBool::new(false))
            });
            cx.spawn(async move |this, cx| {
                let built = build.await;
                let _ = this.update(cx, |this, _| {
                    this.code_indexes.building.remove(&root);
                    this.code_indexes
                        .insert_text(root, Arc::new(built), Instant::now());
                });
            })
            .detach();
        }
        cached.map(|(index, _)| index)
    }

    /// Searches the files for the query, cancelling the search before.
    pub(super) fn search_text(&mut self, cx: &mut Context<Self>) {
        let latest = self
            .menu
            .code_search
            .as_ref()
            .and_then(|code| code.latest.clone());
        let text_index = latest.and_then(|index| self.text_index_for(&index, cx));
        let Some(code) = &mut self.menu.code_search else {
            return;
        };
        code.text_cancel.store(true, Ordering::Release);
        let cancel = Arc::new(AtomicBool::new(false));
        code.text_cancel = cancel.clone();
        let Some(index) = code.latest.clone() else {
            return;
        };
        let query = code.text_query();
        if query.text.trim().is_empty() {
            code.lines = Lines::default();
            code.text_task = None;
            cx.notify();
            return;
        }
        let regex = match query.compile() {
            Ok(regex) => regex,
            Err(error) => {
                code.lines = Lines {
                    error: Some(crate::Error::from(error).to_string()),
                    ..Lines::default()
                };
                code.text_task = None;
                cx.notify();
                return;
            }
        };
        let shown_regex = regex.clone();
        let excluded = Exclusions::matcher(cx, index.root());
        let scope = code.scope.clone();
        let token = code.search.clone();
        let background = cx.background_executor().clone();
        code.text_task = Some(cx.spawn(async move |this, cx| {
            background.timer(PAUSE).await;
            if cancel.load(Ordering::Acquire) {
                return;
            }
            let searched = index.clone();
            let running = cancel.clone();
            let found = background
                .spawn(async move {
                    let files: Vec<usize> = (0..searched.files().len())
                        .filter(|&file| {
                            let path = &searched.files()[file];
                            !excluded.excludes(path)
                                && scope.as_deref().is_none_or(|scope| within(path, scope))
                        })
                        .collect();
                    let names: Vec<&str> = files
                        .iter()
                        .map(|&file| searched.files()[file].as_str())
                        .collect();
                    let plan = TextIndex::plan(&query.text, query.case_sensitive, query.regex);
                    let narrowed = text_index.as_ref().zip(plan).map(|(text, needed)| {
                        let candidates = text.candidates(&needed);
                        (text.clone(), candidates)
                    });
                    let narrowing = narrowed
                        .as_ref()
                        .map(|(text, candidates)| (&**text, candidates));
                    let found =
                        text_search::search(searched.root(), &names, &regex, narrowing, &running);
                    (files, found, narrowed.is_some())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(code) = &mut this.menu.code_search else {
                    return;
                };
                if code.search != token || cancel.load(Ordering::Acquire) {
                    return;
                }
                let (files, found, indexed) = found;
                code.lines = Lines {
                    hits: found.hits,
                    index: Some(index),
                    files,
                    searched: found.searched,
                    truncated: found.truncated,
                    indexed,
                    regex: Some(shown_regex),
                    error: None,
                };
                code.selected = 0;
                code.scroll.scroll_to_item(0, ScrollStrategy::Top);
                code.text_task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn toggle_text_option(&mut self, toggle: Toggle, cx: &mut Context<Self>) {
        let Some(code) = &mut self.menu.code_search else {
            return;
        };
        let options = &mut code.options;
        match toggle {
            Toggle::Case => options.case_sensitive = !options.case_sensitive,
            Toggle::Word => options.whole_word = !options.whole_word,
            Toggle::Regex => options.regex = !options.regex,
        }
        self.search_text(cx);
    }
}
