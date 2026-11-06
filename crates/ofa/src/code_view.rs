//! Code tabs: a local source file, edited beside the workspace's terminals
//! and pages, with its definitions listed as an outline. The terminal
//! editor stays a click away, at the caret's line.
//!
//! A tab keeps only the file's path and the line it opened at; the window
//! keeps each tab's view, made when the tab opens or is first seen after a
//! restart. The view's [`CodeEditor`] reads, colours, saves, and watches the
//! file; the outline is scanned again off the UI thread whenever the text
//! changes.

pub(crate) mod blame;
pub(crate) mod buffer;
mod changes;
mod comment;
mod edit;
mod error;
mod header;
pub(crate) mod navigate;
mod preview;
mod references;
mod render;
pub(crate) mod shown;

pub(crate) use edit::{CodeEditor, LspAsk, OpenCommit, State as EditorState, write};
pub(crate) use error::Error;

use crate::{
    HerdrWindow,
    browser::{Location, Pick, Store, TabId},
    code_index::{self, Kind, Language},
    editor::EditorTarget,
    window::Flash,
};
use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, path::Path, rc::Rc};

/// Definitions listed at most.
const MAX_OUTLINE: usize = 5_000;
/// How long the outline waits after an edit before scanning again.
const OUTLINE_DELAY: std::time::Duration = std::time::Duration::from_millis(200);

/// The local file a code tab shows, and the line it opened at. Saved with
/// the tabs, so it is checked again whenever it is read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SavedCodeFile")]
pub(crate) struct CodeFile {
    pub(crate) path: String,
    pub(crate) line: Option<u32>,
}

#[derive(Deserialize)]
struct SavedCodeFile {
    path: String,
    line: Option<u32>,
}

impl TryFrom<SavedCodeFile> for CodeFile {
    type Error = crate::Error;

    fn try_from(saved: SavedCodeFile) -> crate::Result<Self> {
        if saved.path.is_empty()
            || saved.path.len() > 4096
            || saved.path.chars().any(char::is_control)
            || !Path::new(&saved.path).is_absolute()
        {
            return Err(crate::Error::CodeView(Error::InvalidFile));
        }
        Ok(Self {
            path: saved.path,
            line: saved.line,
        })
    }
}

impl CodeFile {
    /// The file's name, as its tab is titled.
    pub(crate) fn name(&self) -> &str {
        Path::new(&self.path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&self.path)
    }
}

/// One definition in the outline.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    name: String,
    kind: Kind,
    line: u32,
}

/// The definitions of `text`, a file at `path`, as the outline lists them.
fn outline(path: &Path, text: &str) -> Vec<Entry> {
    path.to_str()
        .and_then(Language::of)
        .map(|language| code_index::scan(language, text, MAX_OUTLINE))
        .unwrap_or_default()
        .into_iter()
        .map(|found| Entry {
            name: found.name,
            kind: found.kind,
            line: found.line,
        })
        .collect()
}

pub(crate) struct CodeView {
    /// The editor's, so the window can focus the tab.
    pub(crate) focus: FocusHandle,
    pub(crate) editor: Entity<CodeEditor>,
    entries: Vec<Entry>,
    /// The editor revision the outline was scanned from, to scan only when
    /// it changed.
    outlined: Option<u64>,
    /// The scan under way; a newer edit replaces it, dropping the old one.
    outlining: Option<Task<()>>,
    outline: bool,
    /// Closing was refused once for unsaved changes; the next close
    /// discards them.
    warned_close: bool,
    /// The tab's width as last laid out, which decides whether the outline
    /// fits.
    width: Rc<Cell<f32>>,
    /// The commit a click on a blame annotation asked to see, shown on the
    /// next window tick, which has the window to open the review in.
    blamed: Option<String>,
    /// The places the last Shift-F12 found, listed under the text.
    references: Option<references::References>,
    /// The rename field, while it is open, and whether it waits for focus.
    renaming: Option<references::Renaming>,
    focus_rename: bool,
    /// A Markdown file's preview beside its text.
    markdown: preview::Markdown,
    /// What the editor asked of the window since the last tick.
    window_asks: Vec<navigate::WindowAsk>,
    _window_asked: Subscription,
    _blamed: Subscription,
    _changed: Subscription,
    /// The editor's asks of its language server.
    _asked: Subscription,
}

impl CodeView {
    /// The caret's line, and how many lines the file has once read.
    #[cfg(test)]
    pub(crate) fn shown(&self, cx: &App) -> (u32, Option<usize>) {
        let editor = self.editor.read(cx);
        let lines = (editor.state == edit::State::Ready).then(|| editor.text().lines().count());
        (editor.caret_line(), lines)
    }
}

impl HerdrWindow {
    /// Opens `target` in a code tab of the focused workspace, or brings
    /// back the tab already showing that file, at the target's line.
    pub(crate) fn open_code_view(
        &mut self,
        target: &EditorTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((scope, workspace)) = self.browser_key() else {
            self.show_flash(
                Flash::warning(crate::i18n::tr("Open a workspace first")),
                cx,
            );
            return;
        };
        let Some(path) = target.path.to_str().map(str::to_owned) else {
            self.show_flash(
                Flash::warning(crate::Error::CodeView(Error::InvalidFile).to_string()),
                cx,
            );
            return;
        };
        let existing = cx.try_global::<Store>().and_then(|store| {
            store
                .in_workspace(&scope, &workspace)
                .find(|tab| {
                    matches!(&tab.location, Some(Location::Code { file }) if file.path == path)
                })
                .map(|tab| tab.id)
        });
        let file = CodeFile {
            path,
            line: target.line,
        };
        let opened = existing.or_else(|| {
            Store::update(cx, |store| {
                store.open(scope, &workspace, Some(Location::Code { file }), None)
            })
        });
        let Some(id) = opened else {
            self.show_flash(
                Flash::warning(crate::i18n::tr("Too many tabs are open")),
                cx,
            );
            return;
        };
        self.ide.history.opened(target.path.clone());
        let made = self.ensure_code_view(id, cx);
        let Some(view) = self.code_views.get(&id) else {
            return;
        };
        let focus = view.focus.clone();
        view.editor.update(cx, |editor, cx| {
            // An agent may have changed the file since, and the line came
            // from a newer index; unsaved text stays as it is.
            if !made && !editor.is_dirty() {
                editor.reload_at(target.line, cx);
            } else if let Some(line) = target.line {
                editor.go_to(line, cx);
            }
        });
        // IDE mode keeps code tabs in the editor group, above the terminal.
        match self.ide_editor_group() {
            Some(group) => {
                self.reveal_in_tree(&target.path);
                self.activate_group(group, window, cx);
                self.move_tab_to_group(Pick::Page(id), group, window, cx);
            }
            None => self.show_browser_tab(id, window, cx),
        }
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Makes `id`'s view from its tab, if the window has none yet. Whether
    /// it was made.
    fn ensure_code_view(&mut self, id: TabId, cx: &mut Context<Self>) -> bool {
        if self.code_views.contains_key(&id) {
            return false;
        }
        let Some(Location::Code { file }) = cx
            .try_global::<Store>()
            .and_then(|store| store.get(id))
            .and_then(|tab| tab.location.clone())
        else {
            return false;
        };
        let editor = cx.new(|cx| CodeEditor::new(file.path.into(), file.line, cx));
        let changed = cx.subscribe(&editor, move |this, _, _: &edit::Changed, cx| {
            this.code_view_changed(id, cx);
        });
        let asked = cx.subscribe(&editor, move |this, _, ask: &LspAsk, cx| {
            this.lsp_ask(id, *ask, cx);
        });
        let window_asked = cx.subscribe(&editor, move |this, _, ask: &navigate::WindowAsk, cx| {
            if let Some(view) = this.code_views.get_mut(&id) {
                view.window_asks.push(*ask);
                cx.notify();
            }
        });
        let blamed = cx.subscribe(&editor, move |this, _, open: &OpenCommit, cx| {
            if let Some(view) = this.code_views.get_mut(&id) {
                view.blamed = Some(open.hash.clone());
                cx.notify();
            }
        });
        let focus = editor.read(cx).focus.clone();
        self.code_views.insert(
            id,
            CodeView {
                focus,
                editor,
                entries: Vec::new(),
                outlined: None,
                outlining: None,
                outline: true,
                warned_close: false,
                width: Rc::default(),
                blamed: None,
                references: None,
                renaming: None,
                focus_rename: false,
                markdown: Default::default(),
                window_asks: Vec::new(),
                _window_asked: window_asked,
                _blamed: blamed,
                _changed: changed,
                _asked: asked,
            },
        );
        true
    }

    /// The editor's text or state changed: the header redraws, and the
    /// outline is scanned again off the UI thread when the text differs.
    fn code_view_changed(&mut self, id: TabId, cx: &mut Context<Self>) {
        cx.notify();
        let Some(view) = self.code_views.get_mut(&id) else {
            return;
        };
        view.warned_close = false;
        self.prepare_markdown(id, cx);
        let Some(view) = self.code_views.get_mut(&id) else {
            return;
        };
        let editor = view.editor.read(cx);
        let revision = editor.revision();
        if editor.state != edit::State::Ready || view.outlined == Some(revision) {
            return;
        }
        let text = editor.text().to_owned();
        let path = editor.path().to_owned();
        // A first scan runs at once; while typing, a burst scans once after.
        let delay = match view.outlined {
            Some(_) => OUTLINE_DELAY,
            None => std::time::Duration::ZERO,
        };
        view.outlining = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let entries = cx
                .background_executor()
                .spawn(async move { outline(&path, &text) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(view) = this.code_views.get_mut(&id) else {
                    return;
                };
                if view.editor.read(cx).revision() == revision {
                    view.entries = entries;
                    view.outlined = Some(revision);
                    cx.notify();
                }
            });
        }));
    }

    /// Runs every window tick: code tabs a group of the focused workspace
    /// shows with no view yet, such as ones restored from the last run, get
    /// one; the views of closed tabs go.
    pub(crate) fn poll_code_views(&mut self, cx: &mut Context<Self>) {
        let Some(store) = cx.try_global::<Store>() else {
            self.code_views.clear();
            return;
        };
        self.code_views.retain(|id, _| store.get(*id).is_some());
        let Some((scope, workspace)) = self.browser_key() else {
            return;
        };
        // Only a tab a group shows is read: a restored or background code
        // tab costs nothing (no file read, colouring or language server)
        // until it is brought up.
        let shown = self.shown_pages();
        let missing: Vec<TabId> = store
            .in_workspace(&scope, &workspace)
            .filter(|tab| {
                shown.contains(&tab.id)
                    && matches!(tab.location, Some(Location::Code { .. }))
                    && !self.code_views.contains_key(&tab.id)
            })
            .map(|tab| tab.id)
            .collect();
        for id in missing {
            self.ensure_code_view(id, cx);
        }
    }

    /// Shows the commits blame annotations were clicked for, each in the
    /// review at its file. Runs every window tick.
    pub(crate) fn open_blamed_commits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked: Vec<(String, std::path::PathBuf)> = self
            .code_views
            .values_mut()
            .filter_map(|view| Some((view.blamed.take()?, view.editor.read(cx).path().to_owned())))
            .collect();
        for (hash, path) in asked {
            let Ok(revision) = crate::review::Revision::parse(&hash) else {
                continue;
            };
            let relative = self
                .git
                .tracked()
                .and_then(|input| input.checkout.as_deref())
                .and_then(|checkout| path.strip_prefix(checkout).ok())
                .and_then(Path::to_str)
                .map(|relative| relative.replace('\\', "/"));
            self.open_review_scoped(crate::review::Scope::Commit(revision), window, cx);
            if let Some(relative) = relative {
                self.reveal_review_file(&relative);
            }
        }
    }

    /// Whether code tab `id` has changes not yet written to its file.
    pub(crate) fn code_unsaved(&self, id: TabId, cx: &App) -> bool {
        self.code_views
            .get(&id)
            .is_some_and(|view| view.editor.read(cx).is_dirty())
    }

    /// Whether closing tab `id` waits: its file has unsaved changes, and
    /// this is the first try since they were made. The second discards them.
    pub(crate) fn keep_unsaved_code(&mut self, id: TabId, cx: &mut Context<Self>) -> bool {
        if !self.code_unsaved(id, cx) {
            return false;
        }
        let Some(view) = self.code_views.get_mut(&id) else {
            return false;
        };
        if std::mem::replace(&mut view.warned_close, true) {
            return false;
        }
        self.show_flash(
            Flash::warning(crate::i18n::tr(
                "This file has unsaved changes. Save them, or close again to discard them.",
            )),
            cx,
        );
        true
    }

    /// Opens tab `id`'s file in the terminal editor, at the caret's line,
    /// beside the focused pane.
    fn open_code_view_in_editor(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some(view) = self.code_views.get(&id) else {
            return;
        };
        let editor = view.editor.read(cx);
        let target = EditorTarget {
            path: editor.path().to_owned(),
            line: Some(editor.caret_line()),
        };
        self.open_in_editor(&target, None, cx);
    }
}

#[cfg(test)]
mod tests;
