//! The window's language servers: which code tab each serves, starting
//! them off the UI thread, keeping their documents current, and routing
//! what they send back to the editors. It runs on the window's tick, a
//! bounded number of messages at a time, and from the editors' asks.
use super::{
    connection::{Connection, Incoming},
    protocol::{self, Lines},
    servers,
    session::{Key, Pending, Phase, Session},
};
use crate::{HerdrWindow, browser::TabId, code_view::LspAsk, editor::EditorTarget};
use gpui::{prelude::*, *};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

/// Messages handled per server each tick; the rest wait for the next.
const DRAIN: usize = 256;
/// How long a server with no open file is kept, in case one opens again.
const IDLE: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub(crate) struct Lsp {
    pub(super) sessions: HashMap<Key, Session>,
    /// Each code tab's server once looked for: `None` when none serves it.
    pub(super) tabs: HashMap<TabId, Option<Key>>,
    /// Tabs whose server is being looked for, and servers being started.
    looking: HashSet<TabId>,
    starting: HashSet<Key>,
    /// Servers that failed to start or stopped; not tried again.
    stopped: HashSet<Key>,
    /// What `features` keeps per tab: diagnostics as sent, and the code
    /// actions last offered.
    pub(super) extra: super::features::Kept,
}

/// What a message asks of the window once the sessions are let go.
enum Landed {
    Jump(EditorTarget),
    Completions {
        tab: TabId,
        offset: usize,
        result: Value,
        key: Key,
    },
    Format {
        tab: TabId,
        revision: u64,
        save: bool,
        result: Option<Value>,
        key: Key,
    },
    Diagnostics {
        tab: TabId,
        params: Value,
        key: Key,
    },
    /// The richer answers, handled in `features`.
    More(super::features::Landed),
}

impl Lsp {
    /// The server key of tab `tab`, once found.
    fn key_of(&self, tab: TabId) -> Option<&Key> {
        self.tabs.get(&tab)?.as_ref()
    }
}

/// Answers a request the server made: the few every client must take,
/// and a refusal for the rest.
fn answer(session: &Session, id: Value, method: &str, params: &Value) {
    let reply = match method {
        "workspace/configuration" => {
            let count = params
                .get("items")
                .and_then(Value::as_array)
                .map_or(0, Vec::len)
                .min(64);
            Some(Value::Array(vec![Value::Null; count]))
        }
        "client/registerCapability"
        | "client/unregisterCapability"
        | "window/workDoneProgress/create"
        | "window/showMessageRequest"
        | "workspace/workspaceFolders" => Some(Value::Null),
        _ => None,
    };
    let _ = match reply {
        Some(result) => session.connection.reply(id, result),
        None => session.connection.refuse(id),
    };
}

impl HerdrWindow {
    /// Runs every window tick: finds the server of each new code tab, lets
    /// go of closed ones, keeps documents current, and handles what the
    /// servers sent.
    pub(crate) fn poll_lsp(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.config.code.language_servers {
            if !self.lsp.tabs.is_empty() || !self.lsp.sessions.is_empty() {
                self.lsp = Lsp::default();
                for view in self.code_views.values() {
                    view.editor.update(cx, |editor, cx| {
                        editor.set_server(false, false, &[]);
                        editor.set_diagnostics(Vec::new(), cx);
                    });
                }
            }
            return;
        }
        let now = Instant::now();
        self.forget_closed_tabs(now);
        self.look_for_servers(cx);
        self.sync_documents(now, cx);
        let landed = self.drain_servers();
        for landed in landed {
            self.land(landed, window, cx);
        }
        self.finish_overdue_formats(now, cx);
        let lsp = &mut self.lsp;
        lsp.sessions.retain(|key, session| {
            let idle = session.idle_since.is_some_and(|since| {
                session.documents.is_empty() && now.duration_since(since) >= IDLE
            });
            if session.phase == Phase::Stopped {
                lsp.stopped.insert(key.clone());
            }
            session.phase != Phase::Stopped && !idle
        });
    }

    fn forget_closed_tabs(&mut self, now: Instant) {
        let closed: Vec<TabId> = self
            .lsp
            .tabs
            .keys()
            .filter(|tab| !self.code_views.contains_key(tab))
            .copied()
            .collect();
        for tab in closed {
            if let Some(Some(key)) = self.lsp.tabs.remove(&tab)
                && let Some(session) = self.lsp.sessions.get_mut(&key)
            {
                session.close(tab, now);
            }
        }
    }

    /// Looks, off the UI thread, for the server and project of each code
    /// tab that has none yet, and starts that server if it is not running.
    fn look_for_servers(&mut self, cx: &mut Context<Self>) {
        let new: Vec<(TabId, std::path::PathBuf, String)> = self
            .code_views
            .iter()
            .filter(|(tab, _)| !self.lsp.tabs.contains_key(tab) && !self.lsp.looking.contains(tab))
            .map(|(tab, view)| {
                let editor = view.editor.read(cx);
                (*tab, editor.path().to_owned(), editor.name().to_owned())
            })
            .collect();
        for (tab, path, name) in new {
            let Some(language) = servers::language(&name) else {
                self.lsp.tabs.insert(tab, None);
                continue;
            };
            self.lsp.looking.insert(tab);
            let found = cx.background_executor().spawn(async move {
                let search = crate::login_env::path().or_else(|| std::env::var_os("PATH"))?;
                let server = servers::pick(language, |command| {
                    crate::dependencies::tools::on_path(command, &search)
                })?;
                let root = servers::root(&path)?;
                let uri = protocol::uri(&path)?;
                Some((server, root, uri, language.id))
            });
            cx.spawn(async move |this, cx| {
                let found = found.await;
                let _ = this.update(cx, |this, cx| {
                    this.lsp.looking.remove(&tab);
                    let Some((server, root, uri, language)) = found else {
                        this.lsp.tabs.insert(tab, None);
                        return;
                    };
                    let key = Key {
                        command: server.command,
                        root,
                    };
                    this.lsp.tabs.insert(tab, Some(key.clone()));
                    if let Some(session) = this.lsp.sessions.get_mut(&key) {
                        session.adopt(tab, uri, language);
                    } else {
                        this.start_server(key, server, tab, uri, language, cx);
                    }
                });
            })
            .detach();
        }
    }

    fn start_server(
        &mut self,
        key: Key,
        server: servers::Server,
        tab: TabId,
        uri: String,
        language: &'static str,
        cx: &mut Context<Self>,
    ) {
        if self.lsp.stopped.contains(&key) || !self.lsp.starting.insert(key.clone()) {
            return;
        }
        let root = key.root.clone();
        let started = cx.background_executor().spawn(async move {
            let connection = Connection::spawn(server.command, server.args, &root)?;
            Session::start(connection, &root)
        });
        cx.spawn(async move |this, cx| {
            let started = started.await;
            let _ = this.update(cx, |this, cx| {
                this.lsp.starting.remove(&key);
                match started {
                    Ok(mut session) => {
                        // Tabs of the same project that found it meanwhile.
                        session.adopt(tab, uri, language);
                        this.lsp.sessions.insert(key, session);
                    }
                    Err(error) => {
                        tracing::warn!(%error, command = key.command, "Could not start a language server");
                        this.lsp.stopped.insert(key);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Sends each document that changed, and tells its editor what the
    /// server can do.
    fn sync_documents(&mut self, now: Instant, cx: &mut Context<Self>) {
        for (tab, key) in &self.lsp.tabs {
            let Some(view) = self.code_views.get(tab) else {
                continue;
            };
            let session = key.as_ref().and_then(|key| self.lsp.sessions.get_mut(key));
            let ready = session
                .as_ref()
                .is_some_and(|session| session.phase == Phase::Ready);
            // Runs every tick: the triggers are compared in place, not cloned.
            let formats = session.as_ref().is_some_and(|session| session.formats);
            let triggers: &[String] = session.as_ref().map_or(&[], |session| &session.triggers);
            view.editor.update(cx, |editor, _| {
                editor.set_server(ready, ready && formats, triggers)
            });
            let Some(session) = session.filter(|_| ready) else {
                continue;
            };
            let editor = view.editor.read(cx);
            if editor.state != crate::code_view::EditorState::Ready {
                continue;
            }
            let revision = editor.revision();
            if session.wants(*tab, revision, now, false) {
                session.sync(*tab, revision, editor.text(), now);
            }
        }
    }

    /// Takes what each server sent, answering its requests at once, and
    /// returns what needs the window.
    fn drain_servers(&mut self) -> Vec<Landed> {
        let mut landed = Vec::new();
        for (key, session) in &mut self.lsp.sessions {
            for _ in 0..DRAIN {
                let Some(message) = session.connection.try_recv() else {
                    break;
                };
                match message {
                    Incoming::Response { id, result } => {
                        let Some(pending) = session.pending.remove(&id) else {
                            continue;
                        };
                        match (pending, result) {
                            (Pending::Initialize, Ok(result)) => session.initialized(&result),
                            (Pending::Initialize, Err(_)) => session.phase = Phase::Stopped,
                            (Pending::Definition, Ok(result)) => {
                                landed.extend(protocol::definition(&result).map(|target| {
                                    Landed::Jump(EditorTarget {
                                        path: target.path,
                                        line: Some(target.line),
                                    })
                                }));
                            }
                            (Pending::Complete { tab, offset }, Ok(result)) => {
                                landed.push(Landed::Completions {
                                    tab,
                                    offset,
                                    result,
                                    key: key.clone(),
                                });
                            }
                            (
                                Pending::Format {
                                    tab,
                                    revision,
                                    save,
                                    ..
                                },
                                result,
                            ) => {
                                landed.push(Landed::Format {
                                    tab,
                                    revision,
                                    save,
                                    result: result.ok(),
                                    key: key.clone(),
                                });
                            }
                            (pending, Ok(result)) => {
                                landed.extend(
                                    super::features::landed(pending, result, key).map(Landed::More),
                                );
                            }
                            (_, Err(_)) => {}
                        }
                    }
                    Incoming::Notification { method, params } => {
                        if method == "textDocument/publishDiagnostics"
                            && let Some(tab) = protocol::diagnostics_uri(&params)
                                .and_then(|uri| session.tab_of(uri))
                        {
                            landed.push(Landed::Diagnostics {
                                tab,
                                params,
                                key: key.clone(),
                            });
                        }
                    }
                    Incoming::Request { id, method, params } if method == "workspace/applyEdit" => {
                        let _ = session.connection.reply(id, json!({"applied": true}));
                        if let Some(edit) = params.get("edit") {
                            landed.push(Landed::More(super::features::Landed::Edit {
                                key: key.clone(),
                                edit: edit.clone(),
                            }));
                        }
                    }
                    Incoming::Request { id, method, params } => {
                        answer(session, id, &method, &params)
                    }
                    Incoming::Closed(error) => {
                        if let Some(error) = error {
                            tracing::warn!(%error, command = key.command, "A language server stopped");
                        }
                        session.phase = Phase::Stopped;
                        break;
                    }
                }
            }
        }
        landed
    }

    fn land(&mut self, landed: Landed, window: &mut Window, cx: &mut Context<Self>) {
        let encoding = |this: &Self, key: &Key| {
            this.lsp
                .sessions
                .get(key)
                .map(|session| session.encoding)
                .unwrap_or_default()
        };
        match landed {
            Landed::Jump(target) => self.jump_to(&target, window, cx),
            Landed::Completions {
                tab,
                offset,
                result,
                key,
            } => {
                let encoding = encoding(self, &key);
                if let Some(view) = self.code_views.get(&tab) {
                    view.editor.update(cx, |editor, cx| {
                        let items =
                            protocol::completions(&result, &Lines::new(editor.text()), encoding);
                        editor.show_completions(items, offset, cx);
                    });
                }
            }
            Landed::Format {
                tab,
                revision,
                save,
                result,
                key,
            } => {
                let encoding = encoding(self, &key);
                if let Some(view) = self.code_views.get(&tab) {
                    view.editor.update(cx, |editor, cx| {
                        let current = editor.revision() == revision;
                        let edits = match (&result, current) {
                            (Some(result), true) => {
                                protocol::edits(result, &Lines::new(editor.text()), encoding)
                            }
                            _ => Vec::new(),
                        };
                        editor.apply_format(&edits, current.then_some(revision), save, cx);
                    });
                }
            }
            Landed::More(landed) => self.land_more(landed, cx),
            Landed::Diagnostics { tab, params, key } => {
                self.lsp.extra.diagnostics.insert(tab, params.clone());
                let encoding = encoding(self, &key);
                if let Some(view) = self.code_views.get(&tab) {
                    view.editor.update(cx, |editor, cx| {
                        let found =
                            protocol::diagnostics(&params, &Lines::new(editor.text()), encoding);
                        editor.set_diagnostics(found, cx);
                    });
                }
            }
        }
    }

    /// A save that waited on a format too long goes ahead without it.
    fn finish_overdue_formats(&mut self, now: Instant, cx: &mut Context<Self>) {
        let late: Vec<Pending> = self
            .lsp
            .sessions
            .values_mut()
            .flat_map(|session| session.overdue_formats(now))
            .collect();
        for pending in late {
            if let Pending::Format { tab, save, .. } = pending
                && let Some(view) = self.code_views.get(&tab)
            {
                view.editor
                    .update(cx, |editor, cx| editor.apply_format(&[], None, save, cx));
            }
        }
    }

    /// An editor asks for a definition, completions, or a format: the
    /// document is sent first if it changed, then the request.
    pub(crate) fn lsp_ask(&mut self, tab: TabId, ask: LspAsk, cx: &mut Context<Self>) {
        let now = Instant::now();
        let Some(view) = self.code_views.get(&tab) else {
            return;
        };
        let session = self
            .lsp
            .key_of(tab)
            .cloned()
            .and_then(|key| self.lsp.sessions.get_mut(&key))
            .filter(|session| session.phase == Phase::Ready);
        let Some(session) = session else {
            if let LspAsk::Format { save: true } = ask {
                view.editor
                    .update(cx, |editor, cx| editor.apply_format(&[], None, true, cx));
            }
            return;
        };
        let editor = view.editor.read(cx);
        let revision = editor.revision();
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
        let lines = Lines::new(editor.text());
        let encoding = session.encoding;
        let (tab_size, spaces) = editor.indent_style();
        let asked = match ask {
            LspAsk::Definition { offset } => session.ask(
                "textDocument/definition",
                protocol::at(&uri, lines.position(offset, encoding)),
                Pending::Definition,
            ),
            LspAsk::Complete { offset } => {
                let mut params = protocol::at(&uri, lines.position(offset, encoding));
                params["context"] = json!({"triggerKind": 1});
                session.ask(
                    "textDocument/completion",
                    params,
                    Pending::Complete { tab, offset },
                )
            }
            LspAsk::Rename { .. } | LspAsk::ChooseAction { .. } => {
                return self.ask_more(tab, ask, cx);
            }
            LspAsk::Hover { .. }
            | LspAsk::References { .. }
            | LspAsk::Signature { .. }
            | LspAsk::CodeActions { .. } => {
                let params =
                    super::features::params(&uri, &lines, encoding, ask, &self.lsp.extra, tab);
                match params {
                    Some((method, params, pending)) => session.ask(method, params, pending),
                    None => return,
                }
            }
            LspAsk::Format { save } => session.ask(
                "textDocument/formatting",
                protocol::formatting(&uri, tab_size, spaces),
                Pending::Format {
                    tab,
                    revision,
                    save,
                    asked: now,
                },
            ),
        };
        if asked.is_err()
            && let LspAsk::Format { save: true } = ask
        {
            view.editor
                .update(cx, |editor, cx| editor.apply_format(&[], None, true, cx));
        }
    }
}

#[cfg(test)]
impl HerdrWindow {
    /// Serves tab `tab`, the file at `path`, with a server on the far side
    /// of two pipes, returned as what the server reads and writes.
    pub(crate) fn serve_over_pipes(
        &mut self,
        tab: TabId,
        path: &std::path::Path,
    ) -> (std::io::PipeReader, std::io::PipeWriter) {
        #![allow(clippy::unwrap_used)]
        let (client_reads, server_writes) = std::io::pipe().unwrap();
        let (server_reads, client_writes) = std::io::pipe().unwrap();
        let root = path.parent().unwrap().to_owned();
        let key = Key {
            command: "fake-server",
            root: root.clone(),
        };
        let mut session =
            Session::start(Connection::over(client_reads, client_writes, None), &root).unwrap();
        session.adopt(tab, protocol::uri(path).unwrap(), "rust");
        self.lsp.tabs.insert(tab, Some(key.clone()));
        self.lsp.sessions.insert(key, session);
        (server_reads, server_writes)
    }
}
