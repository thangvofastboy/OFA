//! One running language server: its process, a thread reading its output
//! and one writing its input, joined to the window by bounded channels.
//! The window only ever tries to send or receive, so a slow or stuck
//! server can never block drawing; when the outgoing queue is full the
//! request is refused instead. Dropping the connection asks the server to
//! exit and reaps it on a thread of its own.
use super::{Error, transport};
use serde_json::{Value, json};
use std::{
    io::{BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    thread,
    time::{Duration, Instant},
};

/// Messages queued each way at most.
const QUEUE: usize = 256;
/// How long a server is given to exit on its own before it is killed.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// A failed request's reason, as the server gave it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) code: i64,
    pub(crate) message: String,
}

/// What the server sent.
#[derive(Debug)]
pub(crate) enum Incoming {
    Response {
        id: u64,
        result: Result<Value, Refusal>,
    },
    Notification {
        method: String,
        params: Value,
    },
    /// The server asks the client something, and waits for the answer.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    /// The server's output ended, cleanly or with why.
    Closed(Option<Error>),
}

/// Sorts one message the server sent.
fn classify(message: Value) -> Option<Incoming> {
    let method = message
        .get("method")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let id = message.get("id").cloned();
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    match (method, id) {
        (Some(method), Some(id)) => Some(Incoming::Request { id, method, params }),
        (Some(method), None) => Some(Incoming::Notification { method, params }),
        (None, Some(id)) => {
            let id = id.as_u64()?;
            let result = match message.get("error") {
                Some(error) => Err(Refusal {
                    code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                    message: error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .chars()
                        .take(500)
                        .collect(),
                }),
                None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
            };
            Some(Incoming::Response { id, result })
        }
        (None, None) => None,
    }
}

pub(crate) struct Connection {
    outgoing: SyncSender<Value>,
    incoming: Receiver<Incoming>,
    next_id: u64,
    child: Option<Child>,
}

impl Connection {
    /// Starts `command` in `root`, with the login shell's environment.
    pub(crate) fn spawn(
        command: &str,
        args: &[&str],
        root: &std::path::Path,
    ) -> Result<Self, Error> {
        let mut process = Command::new(command);
        process
            .args(args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        crate::login_env::apply(&mut process);
        crate::processes::marker::mark(&mut process);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            process.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = process.spawn().map_err(|source| Error::Spawn {
            command: command.to_owned(),
            source,
        })?;
        let (Some(stdout), Some(stdin)) = (child.stdout.take(), child.stdin.take()) else {
            let _ = child.kill();
            return Err(Error::Stopped);
        };
        Ok(Self::over(stdout, stdin, Some(child)))
    }

    /// A connection over `reader` and `writer`, the server's output and
    /// input, and the process behind them when there is one.
    pub(crate) fn over(
        reader: impl Read + Send + 'static,
        mut writer: impl Write + Send + 'static,
        child: Option<Child>,
    ) -> Self {
        let (outgoing, to_write) = mpsc::sync_channel::<Value>(QUEUE);
        let (read, incoming) = mpsc::sync_channel::<Incoming>(QUEUE);
        thread::Builder::new()
            .name("lsp-write".into())
            .spawn(move || {
                for message in to_write {
                    if transport::write(&mut writer, &message).is_err() {
                        return;
                    }
                }
            })
            .ok();
        thread::Builder::new()
            .name("lsp-read".into())
            .spawn(move || {
                let mut reader = BufReader::new(reader);
                loop {
                    match transport::read(&mut reader) {
                        Ok(Some(message)) => {
                            let Some(message) = classify(message) else {
                                continue;
                            };
                            // The window drains this every tick; waiting
                            // here only slows a server that floods it.
                            if read.send(message).is_err() {
                                return;
                            }
                        }
                        Ok(None) => {
                            let _ = read.send(Incoming::Closed(None));
                            return;
                        }
                        Err(error) => {
                            let _ = read.send(Incoming::Closed(Some(error)));
                            return;
                        }
                    }
                }
            })
            .ok();
        Self {
            outgoing,
            incoming,
            next_id: 0,
            child,
        }
    }

    fn send(&self, message: Value) -> Result<(), Error> {
        self.outgoing
            .try_send(message)
            .map_err(|error| match error {
                TrySendError::Full(_) => Error::Busy,
                TrySendError::Disconnected(_) => Error::Stopped,
            })
    }

    /// Sends a request; its response comes back with the returned id.
    pub(crate) fn request(&mut self, method: &str, params: Value) -> Result<u64, Error> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        Ok(id)
    }

    pub(crate) fn notify(&self, method: &str, params: Value) -> Result<(), Error> {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    /// Answers a request the server made.
    pub(crate) fn reply(&self, id: Value, result: Value) -> Result<(), Error> {
        self.send(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    /// Refuses a request the server made that OFA does not handle.
    pub(crate) fn refuse(&self, id: Value) -> Result<(), Error> {
        self.send(json!({"jsonrpc": "2.0", "id": id,
            "error": {"code": -32601, "message": "Method not found"}}))
    }

    /// The next message the server sent, without waiting.
    pub(crate) fn try_recv(&self) -> Option<Incoming> {
        match self.incoming.try_recv() {
            Ok(message) => Some(message),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Incoming::Closed(None)),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // Best effort: a server that reads its input exits by itself.
        let _ = self.send(json!({"jsonrpc": "2.0", "id": 0, "method": "shutdown"}));
        let _ = self.send(json!({"jsonrpc": "2.0", "method": "exit"}));
        let Some(mut child) = self.child.take() else {
            return;
        };
        thread::Builder::new()
            .name("lsp-reap".into())
            .spawn(move || {
                let deadline = Instant::now() + EXIT_GRACE;
                while Instant::now() < deadline {
                    if !matches!(child.try_wait(), Ok(None)) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                let _ = child.kill();
                let _ = child.wait();
            })
            .ok();
    }
}

#[cfg(test)]
mod tests;
