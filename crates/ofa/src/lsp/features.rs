//! The window's side of the language server's richer answers: asking for
//! documentation, references, signatures and code actions, and placing
//! what lands: the card and signature in the editor, the references in the
//! tab's list, and a rename's or an action's edits in every file they
//! touch. A file open in a code tab is edited there, as typing would, so
//! undo takes it back; any other is read, edited and written in the
//! background.
use super::{
    protocol::{Encoding, Lines},
    results::{self, Action, FileEdits, Location, Signature},
    session::{Key, Pending, Phase},
};
use crate::{HerdrWindow, browser::TabId, code_view::LspAsk, i18n::trf, window::Flash};
use gpui::Context;
use serde_json::Value;
use std::{collections::HashMap, path::PathBuf};

/// Per tab: the diagnostics the server last sent, as it sent them, and the
/// code actions it last offered.
#[derive(Default)]
pub(crate) struct Kept {
    pub(super) diagnostics: HashMap<TabId, Value>,
    actions: HashMap<TabId, (Key, Vec<Action>)>,
}

/// An answer that needs the window.
pub(crate) enum Landed {
    Hover {
        tab: TabId,
        offset: usize,
        text: Option<String>,
    },
    References {
        tab: TabId,
        found: Vec<Location>,
    },
    Edit {
        key: Key,
        edit: Value,
    },
    Signature {
        tab: TabId,
        signature: Option<Signature>,
    },
    Actions {
        tab: TabId,
        key: Key,
        actions: Vec<Action>,
    },
}

/// What a response to `pending` brings the window, if it is one of these.
pub(super) fn landed(pending: Pending, result: Value, key: &Key) -> Option<Landed> {
    Some(match pending {
        Pending::Hover { tab, offset } => Landed::Hover {
            tab,
            offset,
            text: results::hover(&result),
        },
        Pending::References { tab } => Landed::References {
            tab,
            found: results::locations(&result),
        },
        Pending::Edit => Landed::Edit {
            key: key.clone(),
            edit: result,
        },
        Pending::Signature { tab } => Landed::Signature {
            tab,
            signature: results::signature(&result),
        },
        Pending::Actions { tab } => Landed::Actions {
            tab,
            key: key.clone(),
            actions: results::code_actions(&result),
        },
        Pending::Initialize
        | Pending::Definition
        | Pending::Complete { .. }
        | Pending::Format { .. } => {
            return None;
        }
    })
}

/// The request `ask` makes of the server for tab `tab`'s document `uri`.
pub(super) fn params(
    uri: &str,
    lines: &Lines,
    encoding: Encoding,
    ask: LspAsk,
    kept: &Kept,
    tab: TabId,
) -> Option<(&'static str, Value, Pending)> {
    let at = |offset: usize| super::protocol::at(uri, lines.position(offset, encoding));
    Some(match ask {
        LspAsk::Hover { offset } => (
            "textDocument/hover",
            at(offset),
            Pending::Hover { tab, offset },
        ),
        LspAsk::References { offset } => (
            "textDocument/references",
            results::references(uri, lines.position(offset, encoding)),
            Pending::References { tab },
        ),
        LspAsk::Signature { offset } => (
            "textDocument/signatureHelp",
            at(offset),
            Pending::Signature { tab },
        ),
        LspAsk::CodeActions { start, end } => {
            let range = serde_json::json!({
                "start": lines.position(start, encoding),
                "end": lines.position(end, encoding),
            });
            let line = |position: &Value| position.get("line").and_then(Value::as_u64).unwrap_or(0);
            let diagnostics = kept
                .diagnostics
                .get(&tab)
                .map(|params| {
                    results::diagnostics_on(params, line(&range["start"]), line(&range["end"]))
                })
                .unwrap_or_default();
            (
                "textDocument/codeAction",
                results::code_action(uri, range, &diagnostics),
                Pending::Actions { tab },
            )
        }
        _ => return None,
    })
}

impl HerdrWindow {
    /// The asks that need the window first: a rename's new name, and the
    /// action the user picked.
    pub(super) fn ask_more(&mut self, tab: TabId, ask: LspAsk, cx: &mut Context<Self>) {
        match ask {
            LspAsk::Rename { offset } => self.begin_symbol_rename(tab, offset, cx),
            LspAsk::ChooseAction { index } => {
                let Some((key, action)) = self
                    .lsp
                    .extra
                    .actions
                    .remove(&tab)
                    .and_then(|(key, actions)| Some((key, actions.into_iter().nth(index)?)))
                else {
                    return;
                };
                if let Some(edit) = &action.edit {
                    self.apply_workspace_edit(&key, edit, cx);
                }
                if let (Some(command), Some(session)) = (
                    action.command.as_ref().and_then(results::execute),
                    self.lsp.sessions.get_mut(&key),
                ) {
                    let _ = session.ask("workspace/executeCommand", command, Pending::Edit);
                }
            }
            _ => {}
        }
    }

    /// Asks the server to rename the symbol at `offset` in tab `tab` to `name`.
    pub(crate) fn rename_symbol(
        &mut self,
        tab: TabId,
        offset: usize,
        name: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.code_views.get(&tab) else {
            return;
        };
        let Some(key) = self.lsp.tabs.get(&tab).cloned().flatten() else {
            return;
        };
        let Some(session) = self
            .lsp
            .sessions
            .get_mut(&key)
            .filter(|session| session.phase == Phase::Ready)
        else {
            return;
        };
        let editor = view.editor.read(cx);
        let revision = editor.revision();
        let now = std::time::Instant::now();
        if session.wants(tab, revision, now, true) {
            session.sync(tab, revision, editor.text(), now);
        }
        let Some(uri) = session
            .documents
            .get(&tab)
            .map(|document| document.uri.clone())
        else {
            return;
        };
        let position = Lines::new(editor.text()).position(offset, session.encoding);
        let _ = session.ask(
            "textDocument/rename",
            results::rename(&uri, position, name),
            Pending::Edit,
        );
    }

    pub(super) fn land_more(&mut self, landed: Landed, cx: &mut Context<Self>) {
        match landed {
            Landed::Hover { tab, offset, text } => {
                if let Some(view) = self.code_views.get(&tab) {
                    view.editor
                        .update(cx, |editor, cx| editor.show_hover(offset, text, cx));
                }
            }
            Landed::Signature { tab, signature } => {
                if let Some(view) = self.code_views.get(&tab) {
                    view.editor
                        .update(cx, |editor, cx| editor.show_signature(signature, cx));
                }
            }
            Landed::References { tab, found } => self.show_references(tab, found, cx),
            Landed::Actions { tab, key, actions } => {
                let titles: Vec<String> =
                    actions.iter().map(|action| action.title.clone()).collect();
                if titles.is_empty() {
                    self.show_flash(Flash::success(crate::i18n::tr("No code actions here")), cx);
                }
                self.lsp.extra.actions.insert(tab, (key, actions));
                if let Some(view) = self.code_views.get(&tab) {
                    view.editor
                        .update(cx, |editor, cx| editor.show_actions(titles, cx));
                }
            }
            Landed::Edit { key, edit } => self.apply_workspace_edit(&key, &edit, cx),
        }
    }

    /// Makes `edit`'s changes: in the code tab showing a file, else in the
    /// file itself, off the UI thread.
    fn apply_workspace_edit(&mut self, key: &Key, edit: &Value, cx: &mut Context<Self>) {
        let encoding = self
            .lsp
            .sessions
            .get(key)
            .map(|session| session.encoding)
            .unwrap_or_default();
        let files = results::workspace_edit(edit);
        if files.is_empty() {
            return;
        }
        let count = files.len();
        let mut elsewhere: Vec<(PathBuf, FileEdits)> = Vec::new();
        for (path, edits) in files {
            let open = self
                .code_views
                .values()
                .find(|view| view.editor.read(cx).path() == path);
            match open {
                Some(view) => view.editor.update(cx, |editor, cx| {
                    let placed = edits.placed(&Lines::new(editor.text()), encoding);
                    editor.apply_edits(&placed, cx);
                }),
                None => elsewhere.push((path, edits)),
            }
        }
        if !elsewhere.is_empty() {
            let write = cx.background_executor().spawn(async move {
                let mut failed = 0usize;
                for (path, edits) in elsewhere {
                    let done = std::fs::read_to_string(&path).ok().and_then(|text| {
                        let placed = edits.placed(&Lines::new(&text), encoding);
                        let mut changed = text;
                        for (range, new) in &placed {
                            if range.end > changed.len()
                                || !changed.is_char_boundary(range.start)
                                || !changed.is_char_boundary(range.end)
                            {
                                return None;
                            }
                            changed.replace_range(range.clone(), new);
                        }
                        crate::code_view::write(&path, changed.as_bytes()).ok()
                    });
                    if done.is_none() {
                        failed += 1;
                    }
                }
                failed
            });
            cx.spawn(async move |this, cx| {
                let failed = write.await;
                let _ = this.update(cx, |this, cx| {
                    if failed > 0 {
                        this.show_flash(
                            Flash::warning(trf("{} files could not be changed", &[&failed])),
                            cx,
                        );
                    }
                });
            })
            .detach();
        }
        if count > 1 {
            self.show_flash(Flash::success(trf("Changed {} files", &[&count])), cx);
        }
    }
}
