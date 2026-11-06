//! Go to Symbol and Go to File: a picker over the focused pane's checkout,
//! as an IDE's quick open. The checkout is found and indexed on the
//! background executor (see `code_index`), kept for the next search, and
//! read again in the background when it has aged, so the picker opens at
//! once on a known checkout. Choosing a row opens it in the terminal editor
//! beside the focused pane (see `editor`), or with the secondary modifier in
//! a code viewer tab.

mod rank;
mod render;
mod replace;
mod text;

pub(crate) use rank::{Mode, Query, rank};
pub(crate) use text::Toggle;

use crate::{
    HerdrWindow,
    code_index::{self, Index},
    editor::EditorTarget,
    menu::Page,
    search_input::{Changed, SearchInput},
};
use gpui::{prelude::*, *};
use rank::Hit;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// How many checkouts' indexes are kept between searches.
const CACHED: usize = 4;
/// An index older than this is read again when a search opens on it.
const FRESH: Duration = Duration::from_secs(30);

/// Indexes of recently searched checkouts, newest first.
#[derive(Default)]
pub(crate) struct Indexes {
    entries: Vec<(Arc<Index>, Instant)>,
    /// Trigram indexes of the same checkouts' text, with when each was
    /// built, and the checkouts whose one is being built.
    texts: Vec<(PathBuf, Arc<crate::text_search::TextIndex>, Instant)>,
    building: std::collections::HashSet<PathBuf>,
    /// The checkouts whose symbol index is being built. A build runs to its
    /// end even when the picker closes, so a large checkout opened and
    /// closed again still gets its index cached.
    indexing: std::collections::HashSet<PathBuf>,
    /// What undoes the latest replacements, newest last. Kept here, with
    /// the window, so it outlives the picker.
    undos: Vec<replace::Step>,
}

impl Indexes {
    fn get(&self, root: &Path) -> Option<&(Arc<Index>, Instant)> {
        self.entries.iter().find(|(index, _)| index.root() == root)
    }

    fn insert(&mut self, index: Arc<Index>, now: Instant) {
        self.entries.retain(|(kept, _)| kept.root() != index.root());
        self.entries.insert(0, (index, now));
        self.entries.truncate(CACHED);
    }
}

/// Where the search's checkout stands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    Locating,
    Indexing,
    Ready,
    Failed(String),
}

pub(crate) struct CodeSearch {
    search: Entity<SearchInput>,
    mode: Mode,
    query: String,
    /// The index `hits` were ranked against, which shows them and opens
    /// them: a hit's item number means nothing in any other index.
    index: Option<Arc<Index>>,
    /// The newest index, which the next ranking reads. It replaces `index`
    /// only together with that ranking's hits.
    latest: Option<Arc<Index>>,
    status: Status,
    /// The checkout this search found, so an index built for it, even by an
    /// earlier picker's build, is taken.
    root: Option<PathBuf>,
    hits: Vec<Hit>,
    selected: usize,
    scroll: UniformListScrollHandle,
    /// The pane the editor opens beside: the one focused when it opened.
    beside: Option<String>,
    /// Stops a background read nobody waits for any more.
    cancelled: Arc<AtomicBool>,
    rank_task: Option<Task<()>>,
    /// The folder of the project searched, or all of it.
    scope: Option<String>,
    /// The Text tab: its toggles, its lines, and the search under way.
    options: text::Options,
    lines: text::Lines,
    text_cancel: Arc<AtomicBool>,
    text_task: Option<Task<()>>,
    /// The replace field, while Replace in Files is open.
    replacing: Option<replace::Replacing>,
    _subscription: Subscription,
}

impl Drop for CodeSearch {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.text_cancel.store(true, Ordering::Release);
    }
}

impl CodeSearch {
    #[cfg(test)]
    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    #[cfg(test)]
    pub(crate) fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    fn query(&self) -> Query {
        Query::parse(&self.query, self.mode)
    }

    /// The file and line the selected row opens at.
    fn target(&self, hit: &Hit) -> Option<EditorTarget> {
        let index = self.index.as_ref()?;
        Some(match hit.of {
            Mode::Symbols => {
                let symbol = index.symbols().get(hit.item)?;
                EditorTarget {
                    path: index.path(symbol.file)?,
                    line: Some(symbol.line),
                }
            }
            Mode::Files | Mode::All | Mode::Text | Mode::Recent => EditorTarget {
                path: index.path(hit.item)?,
                line: self.query().line,
            },
        })
    }
}

impl HerdrWindow {
    /// Opens the picker in `mode` on the focused pane's checkout.
    pub(crate) fn open_code_search(
        &mut self,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_code_search_in(mode, None, window, cx);
    }

    /// Opens the picker in `mode`, searching only `scope`, a folder of the
    /// focused pane's checkout, when one is given: Find in Folder.
    pub(crate) fn open_code_search_in(
        &mut self,
        mode: Mode,
        scope: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.open_menu(window, cx) {
            return;
        }
        self.menu.page = Some(Page::CodeSearch);
        let search = cx.new(SearchInput::new);
        let subscription = cx.subscribe(&search, |this, search, _: &Changed, cx| {
            let query = search.read(cx).text().to_owned();
            if let Some(code) = &mut this.menu.code_search {
                code.query = query;
            }
            this.rank_code_search(cx);
        });
        search.update(cx, |input, cx| {
            input.set_placeholder(placeholder(mode), cx);
            input.set_appearance(self.config.ui.clone(), self.theme.clone(), cx);
            window.focus(&input.focus, cx);
        });
        let snapshot = self.live.snapshot.clone();
        let focused = snapshot.as_deref().and_then(|snapshot| {
            let id = snapshot.focused_pane_id.as_deref()?;
            snapshot.panes.iter().find(|pane| pane.pane_id == id)
        });
        let cwd = focused.and_then(|pane| pane.foreground_cwd.clone().or_else(|| pane.cwd.clone()));
        let mut code = CodeSearch {
            search,
            mode,
            query: String::new(),
            index: None,
            latest: None,
            status: Status::Locating,
            root: None,
            hits: Vec::new(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            beside: focused.map(|pane| pane.pane_id.clone()),
            cancelled: Arc::default(),
            rank_task: None,
            scope: scope.filter(|scope| !scope.is_empty()),
            options: text::Options::default(),
            lines: text::Lines::default(),
            text_cancel: Arc::default(),
            text_task: None,
            replacing: None,
            _subscription: subscription,
        };
        match cwd.filter(|_| !self.selected_is_remote()) {
            Some(cwd) => self.locate_checkout(&code, cwd, cx),
            None => code.status = Status::Failed(crate::Error::CodeIndexRoot.to_string()),
        }
        self.menu.code_search = Some(code);
        cx.notify();
    }

    /// Finds the checkout holding `cwd`, then shows its index.
    fn locate_checkout(&self, code: &CodeSearch, cwd: String, cx: &mut Context<Self>) {
        let cancelled = code.cancelled.clone();
        let token = code.search.clone();
        let found = cx
            .background_executor()
            .spawn(async move { code_index::checkout_root(&cwd, &cancelled) });
        cx.spawn(async move |this, cx| {
            let root = found.await;
            let _ = this.update(cx, |this, cx| {
                if this.code_search_current(&token) {
                    this.checkout_located(root, cx);
                }
            });
        })
        .detach();
    }

    fn code_search_current(&self, token: &Entity<SearchInput>) -> bool {
        self.menu
            .code_search
            .as_ref()
            .is_some_and(|code| code.search == *token)
    }

    fn checkout_located(&mut self, root: crate::Result<PathBuf>, cx: &mut Context<Self>) {
        let root = match root {
            Ok(root) => root,
            Err(error) => return self.fail_code_search(error, cx),
        };
        let cached = self.code_indexes.get(&root).cloned();
        let Some(code) = &mut self.menu.code_search else {
            return;
        };
        let stale = cached
            .as_ref()
            .is_none_or(|(_, built)| built.elapsed() >= FRESH);
        code.root = Some(root.clone());
        if let Some((index, _)) = cached {
            code.latest = Some(index);
            code.status = Status::Ready;
        } else {
            code.status = Status::Indexing;
        }
        if stale && self.code_indexes.indexing.insert(root.clone()) {
            let built = cx.background_executor().spawn({
                let root = root.clone();
                async move { Index::build(&root, &AtomicBool::new(false)).map(Arc::new) }
            });
            cx.spawn(async move |this, cx| {
                let index = built.await;
                let _ = this.update(cx, |this, cx| {
                    this.code_indexes.indexing.remove(&root);
                    this.checkout_indexed(&root, index, cx)
                });
            })
            .detach();
        }
        self.rank_code_search(cx);
    }

    /// Takes the index built for `root`: cached for the next search, and
    /// shown by the open picker when it searches that checkout, even if an
    /// earlier picker started the build.
    fn checkout_indexed(
        &mut self,
        root: &Path,
        index: crate::Result<Arc<Index>>,
        cx: &mut Context<Self>,
    ) {
        let wanted = self
            .menu
            .code_search
            .as_ref()
            .is_some_and(|code| code.root.as_deref() == Some(root));
        let index = match index {
            Ok(index) => {
                self.code_indexes.insert(index.clone(), Instant::now());
                index
            }
            Err(error) if wanted => return self.fail_code_search(error, cx),
            Err(_) => return,
        };
        if !wanted {
            return;
        }
        if let Some(code) = &mut self.menu.code_search {
            code.latest = Some(index);
            code.status = Status::Ready;
        }
        self.rerank_code_search(cx);
    }

    fn fail_code_search(&mut self, error: crate::Error, cx: &mut Context<Self>) {
        if let Some(code) = &mut self.menu.code_search
            && code.latest.is_none()
        {
            code.status = Status::Failed(error.to_string());
        }
        cx.notify();
    }

    /// Ranks the index against the query on the background executor. A
    /// newer ranking drops an unfinished one with its task.
    fn rank_code_search(&mut self, cx: &mut Context<Self>) {
        self.rank_code_search_keeping(false, cx);
    }

    /// [`Self::rank_code_search`] for a refreshed index: the query has not
    /// changed, so the row the user moved to stays selected wherever it
    /// lands, rather than Enter opening another one after a background read.
    fn rerank_code_search(&mut self, cx: &mut Context<Self>) {
        self.rank_code_search_keeping(true, cx);
    }

    fn rank_code_search_keeping(&mut self, keep: bool, cx: &mut Context<Self>) {
        let recent: Vec<PathBuf> = self.ide.history.recent().cloned().collect();
        let Some(code) = &mut self.menu.code_search else {
            return;
        };
        let Some(index) = code.latest.clone() else {
            return;
        };
        if code.mode == Mode::Text {
            return self.search_text(cx);
        }
        let (mode, query, token) = (code.mode, code.query(), code.search.clone());
        let scope = code.scope.clone();
        let excluded = crate::search_scope::Exclusions::matcher(cx, index.root());
        let ranked = index.clone();
        let ranking = cx.background_executor().spawn(async move {
            let recent = recent_items(&ranked, &recent);
            rank(&ranked, mode, &query, &excluded, scope.as_deref(), &recent)
        });
        code.rank_task = Some(cx.spawn(async move |this, cx| {
            let hits = ranking.await;
            let _ = this.update(cx, |this, cx| {
                let Some(code) = &mut this.menu.code_search else {
                    return;
                };
                if code.search != token || code.mode != mode {
                    return;
                }
                let chosen = keep
                    .then(|| {
                        code.hits
                            .get(code.selected)
                            .and_then(|hit| code.target(hit))
                    })
                    .flatten();
                code.index = Some(index);
                code.hits = hits;
                code.rank_task = None;
                let kept = chosen.and_then(|chosen| {
                    code.hits
                        .iter()
                        .position(|hit| code.target(hit).as_ref() == Some(&chosen))
                });
                code.selected = kept.unwrap_or(0);
                match kept {
                    Some(row) => code.scroll.scroll_to_item(row, ScrollStrategy::Center),
                    None => code.scroll.scroll_to_item(0, ScrollStrategy::Top),
                }
                cx.notify();
            });
        }));
    }

    /// Searches the whole project again, not just the folder it opened on.
    fn clear_code_search_scope(&mut self, cx: &mut Context<Self>) {
        if let Some(code) = &mut self.menu.code_search {
            code.scope = None;
        }
        self.rank_code_search(cx);
        cx.notify();
    }

    pub(crate) fn set_code_search_mode(
        &mut self,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(code) = &mut self.menu.code_search else {
            return;
        };
        code.mode = mode;
        code.hits.clear();
        code.lines = text::Lines::default();
        code.selected = 0;
        let search = code.search.clone();
        search.update(cx, |input, cx| {
            input.set_placeholder(placeholder(mode), cx);
            window.focus(&input.focus, cx);
        });
        self.rank_code_search(cx);
        cx.notify();
    }

    /// Opens row `row`: in the editor, or with `in_viewer` in a code tab.
    fn activate_code_search(
        &mut self,
        row: usize,
        in_viewer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(code) = &self.menu.code_search else {
            return;
        };
        let target = match code.mode {
            Mode::Text => code.lines.target(row),
            _ => code.hits.get(row).and_then(|hit| code.target(hit)),
        };
        let Some(target) = target else {
            return;
        };
        let beside = code.beside.clone();
        self.dismiss_menu(window, cx);
        if in_viewer || !crate::editor::SUPPORTED {
            self.jump_to(&target, window, cx);
        } else {
            self.open_in_editor(&target, beside.as_deref(), cx);
        }
    }

    pub(crate) fn code_search_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(code) = &mut self.menu.code_search else {
            return;
        };
        if code.search.read(cx).is_composing() {
            return;
        }
        let keystroke = &event.keystroke;
        let handled = match keystroke.key.as_str() {
            "escape" => {
                self.dismiss_menu(window, cx);
                true
            }
            key @ ("up" | "down") if code.row_count() > 0 => {
                let count = code.row_count();
                let step = if key == "up" { count - 1 } else { 1 };
                code.selected = (code.selected + step) % count;
                code.scroll
                    .scroll_to_item(code.selected, ScrollStrategy::Center);
                cx.notify();
                true
            }
            "tab" => {
                let mode = code.mode.next();
                self.set_code_search_mode(mode, window, cx);
                true
            }
            // Alt-R shows or hides the replace field; Alt-Enter replaces
            // the selected line.
            "r" if code.mode == Mode::Text
                && keystroke.modifiers.alt
                && !keystroke.modifiers.control =>
            {
                self.toggle_replace(window, cx);
                true
            }
            "enter"
                if code.mode == Mode::Text
                    && code.replacing.is_some()
                    && keystroke.modifiers.alt =>
            {
                let row = code.selected;
                self.replace_row(row, cx);
                true
            }
            // As in JetBrains' Find in Files: Alt-C, Alt-W and Alt-X.
            key @ ("c" | "w" | "x")
                if code.mode == Mode::Text
                    && keystroke.modifiers.alt
                    && !keystroke.modifiers.control =>
            {
                let toggle = match key {
                    "c" => Toggle::Case,
                    "w" => Toggle::Word,
                    _ => Toggle::Regex,
                };
                self.toggle_text_option(toggle, cx);
                true
            }
            "enter" => {
                let row = code.selected;
                self.activate_code_search(
                    row,
                    crate::host_keys::secondary(&keystroke.modifiers),
                    window,
                    cx,
                );
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
            window.prevent_default();
        }
    }
}

/// The files of `index` among `recent`, absolute paths newest first, as
/// the index numbers them.
fn recent_items(index: &Index, recent: &[PathBuf]) -> Vec<usize> {
    let wanted: Vec<String> = recent
        .iter()
        .filter_map(|path| path.strip_prefix(index.root()).ok())
        .filter_map(|path| path.to_str())
        .map(|path| path.replace('\\', "/"))
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let found: std::collections::HashMap<&str, usize> = index
        .files()
        .iter()
        .enumerate()
        .filter(|(_, file)| wanted.iter().any(|wanted| wanted == *file))
        .map(|(item, file)| (file.as_str(), item))
        .collect();
    wanted
        .iter()
        .filter_map(|path| found.get(path.as_str()).copied())
        .collect()
}

fn placeholder(mode: Mode) -> &'static str {
    match mode {
        Mode::All => crate::i18n::tr("Search files and symbols by name..."),
        Mode::Symbols => crate::i18n::tr("Go to a function, type, or module..."),
        Mode::Files => crate::i18n::tr("Go to a file, or file:line..."),
        Mode::Text => crate::i18n::tr("Find text in the project's files..."),
        Mode::Recent => crate::i18n::tr("Go to a file opened recently..."),
    }
}

#[cfg(test)]
mod tests;
