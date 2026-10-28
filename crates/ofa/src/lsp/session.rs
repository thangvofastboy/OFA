//! One language server for one project: its connection, whether it has
//! answered `initialize` yet, what it said it can do, the documents it was
//! told about, and the requests waiting on it. Pure bookkeeping, so the
//! window's part only routes what lands.
use super::{
    Error,
    connection::Connection,
    protocol::{self, Encoding},
};
use crate::browser::TabId;
use serde_json::Value;
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

/// Requests waiting at once; a new one past this is refused.
const MAX_PENDING: usize = 64;
/// How long a formatting request may hold up the save waiting on it.
pub(crate) const FORMAT_WAIT: Duration = Duration::from_secs(2);
/// How often a changed document is sent again while it is typed in.
const SYNC_EVERY: Duration = Duration::from_millis(150);

/// A server, by the program it runs and the folder it runs in.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) command: &'static str,
    pub(crate) root: PathBuf,
}

/// What a request was for, so its answer reaches the right editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pending {
    Initialize,
    Definition,
    Complete {
        tab: TabId,
        offset: usize,
    },
    Format {
        tab: TabId,
        revision: u64,
        save: bool,
        asked: Instant,
    },
    Hover {
        tab: TabId,
        offset: usize,
    },
    References {
        tab: TabId,
    },
    /// A rename's workspace edit, or a command's, applied wherever it lands.
    Edit,
    Signature {
        tab: TabId,
    },
    Actions {
        tab: TabId,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Starting,
    Ready,
    /// It stopped or failed; it is not started again this session.
    Stopped,
}

/// A file the server was told about.
#[derive(Debug)]
pub(crate) struct Document {
    pub(crate) uri: String,
    pub(crate) language: &'static str,
    pub(crate) version: i64,
    /// The editor revision last sent, and when.
    pub(crate) sent: Option<(u64, Instant)>,
}

pub(crate) struct Session {
    pub(crate) connection: Connection,
    pub(crate) phase: Phase,
    pub(crate) encoding: Encoding,
    pub(crate) triggers: Vec<String>,
    pub(crate) formats: bool,
    pub(crate) pending: HashMap<u64, Pending>,
    pub(crate) documents: HashMap<TabId, Document>,
    /// When the last document closed, for a server left with none.
    pub(crate) idle_since: Option<Instant>,
}

impl Session {
    /// A session over `connection`, asking it to initialize for `root`.
    pub(crate) fn start(mut connection: Connection, root: &std::path::Path) -> Result<Self, Error> {
        let uri = protocol::uri(root).ok_or_else(|| Error::Path(root.to_owned()))?;
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = connection.request("initialize", protocol::initialize(&uri, &name))?;
        Ok(Self {
            connection,
            phase: Phase::Starting,
            encoding: Encoding::default(),
            triggers: Vec::new(),
            formats: false,
            pending: HashMap::from([(id, Pending::Initialize)]),
            documents: HashMap::new(),
            idle_since: None,
        })
    }

    /// The server answered `initialize`: it is ready once told so.
    pub(crate) fn initialized(&mut self, result: &Value) {
        self.encoding = protocol::encoding(result);
        self.triggers = protocol::trigger_characters(result);
        self.formats = result
            .pointer("/capabilities/documentFormattingProvider")
            .is_some_and(|provider| provider.as_bool() != Some(false));
        self.phase = match self.connection.notify("initialized", serde_json::json!({})) {
            Ok(()) => Phase::Ready,
            Err(_) => Phase::Stopped,
        };
    }

    /// Sends a request for `pending`, unless too many are waiting.
    pub(crate) fn ask(
        &mut self,
        method: &str,
        params: Value,
        pending: Pending,
    ) -> Result<(), Error> {
        if self.pending.len() >= MAX_PENDING || self.phase != Phase::Ready {
            return Err(Error::Busy);
        }
        let id = self.connection.request(method, params)?;
        self.pending.insert(id, pending);
        Ok(())
    }

    /// Starts keeping tab `tab`'s file, `uri`, in `language`; it is
    /// opened with the server on the next sync.
    pub(crate) fn adopt(&mut self, tab: TabId, uri: String, language: &'static str) {
        self.documents.entry(tab).or_insert(Document {
            uri,
            language,
            version: 1,
            sent: None,
        });
        self.idle_since = None;
    }

    /// Whether tab `tab`'s text at `revision` should be sent now: never
    /// yet, or changed and either `now` is past `SYNC_EVERY` since the last
    /// send or a request needs it (`force`).
    pub(crate) fn wants(&self, tab: TabId, revision: u64, now: Instant, force: bool) -> bool {
        match self.documents.get(&tab).map(|document| document.sent) {
            Some(None) => true,
            Some(Some((last, at))) => {
                last != revision && (force || now.duration_since(at) >= SYNC_EVERY)
            }
            None => false,
        }
    }

    /// Tells the server about tab `tab`'s text at `revision`: opens it the
    /// first time, then sends it whole. Ask [`Self::wants`] first.
    pub(crate) fn sync(&mut self, tab: TabId, revision: u64, text: &str, now: Instant) {
        let Some(document) = self.documents.get_mut(&tab) else {
            return;
        };
        let sent = match document.sent {
            None => self.connection.notify(
                "textDocument/didOpen",
                protocol::did_open(&document.uri, document.language, document.version, text),
            ),
            Some((last, _)) if last != revision => {
                document.version += 1;
                self.connection.notify(
                    "textDocument/didChange",
                    protocol::did_change(&document.uri, document.version, text),
                )
            }
            Some(_) => return,
        };
        match sent {
            Ok(()) => document.sent = Some((revision, now)),
            Err(Error::Busy) => {}
            Err(_) => self.phase = Phase::Stopped,
        }
    }

    pub(crate) fn close(&mut self, tab: TabId, now: Instant) {
        if let Some(document) = self.documents.remove(&tab)
            && document.sent.is_some()
        {
            let _ = self
                .connection
                .notify("textDocument/didClose", protocol::did_close(&document.uri));
        }
        if self.documents.is_empty() {
            self.idle_since = Some(now);
        }
    }

    /// The tab a document's URI belongs to.
    pub(crate) fn tab_of(&self, uri: &str) -> Option<TabId> {
        self.documents
            .iter()
            .find(|(_, document)| document.uri == uri)
            .map(|(tab, _)| *tab)
    }

    /// The formats that waited past `FORMAT_WAIT`, taken off the queue, so
    /// their saves go ahead without them.
    pub(crate) fn overdue_formats(&mut self, now: Instant) -> Vec<Pending> {
        let late: Vec<u64> = self
            .pending
            .iter()
            .filter(|(_, pending)| {
                matches!(pending, Pending::Format { asked, .. } if now.duration_since(*asked) >= FORMAT_WAIT)
            })
            .map(|(id, _)| *id)
            .collect();
        late.iter()
            .filter_map(|id| self.pending.remove(id))
            .collect()
    }
}

#[cfg(test)]
mod tests;
