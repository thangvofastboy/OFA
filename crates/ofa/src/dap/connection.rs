//! One running debug adapter: its process, a thread reading its output
//! and one writing its input, joined to the window by bounded channels,
//! as a language server's connection is. Dropping it kills the adapter,
//! which takes the program it debugs with it.
use crate::lsp::transport;
use serde_json::{Value, json};
use std::{
    io::{BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    thread,
};

/// Messages queued each way at most.
const QUEUE: usize = 512;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Could not start the debug adapter {command}; is it installed?")]
    Spawn {
        command: String,
        #[source]
        source: std::io::Error,
    },
    #[error("The debug adapter stopped")]
    Stopped,
    #[error("The debug adapter is too busy to take more requests")]
    Busy,
    #[error("No debug adapter is known for {0}")]
    NoAdapter(String),
    #[error("The project's launch.json could not be read")]
    LaunchFile(#[source] serde_json::Error),
}

/// What the adapter sent.
#[derive(Debug)]
pub(crate) enum Incoming {
    Response {
        request: u64,
        success: bool,
        body: Value,
        message: Option<String>,
    },
    Event {
        event: String,
        body: Value,
    },
    /// The adapter asks the client something, such as to start a terminal.
    Request {
        seq: u64,
        command: String,
    },
    /// The adapter's output ended.
    Closed,
}

fn classify(message: Value) -> Option<Incoming> {
    let text = |key: &str| message.get(key).and_then(Value::as_str).map(str::to_owned);
    match text("type")?.as_str() {
        "response" => Some(Incoming::Response {
            request: message.get("request_seq")?.as_u64()?,
            success: message.get("success").and_then(Value::as_bool) == Some(true),
            body: message.get("body").cloned().unwrap_or(Value::Null),
            message: text("message").map(|reason| reason.chars().take(500).collect()),
        }),
        "event" => Some(Incoming::Event {
            event: text("event")?,
            body: message.get("body").cloned().unwrap_or(Value::Null),
        }),
        "request" => Some(Incoming::Request {
            seq: message.get("seq")?.as_u64()?,
            command: text("command")?,
        }),
        _ => None,
    }
}

pub(crate) struct Connection {
    outgoing: SyncSender<Value>,
    incoming: Receiver<Incoming>,
    seq: u64,
    child: Option<Child>,
}

impl Connection {
    /// Starts `command` in `cwd`, with the login shell's environment.
    pub(crate) fn spawn(
        command: &str,
        args: &[String],
        cwd: &std::path::Path,
    ) -> Result<Self, Error> {
        let mut process = Command::new(command);
        process
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        crate::login_env::apply(&mut process);
        crate::processes::marker::mark(&mut process);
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

    /// A connection over the adapter's output and input.
    pub(crate) fn over(
        reader: impl Read + Send + 'static,
        mut writer: impl Write + Send + 'static,
        child: Option<Child>,
    ) -> Self {
        let (outgoing, to_write) = mpsc::sync_channel::<Value>(QUEUE);
        let (read, incoming) = mpsc::sync_channel::<Incoming>(QUEUE);
        thread::Builder::new()
            .name("dap-write".into())
            .spawn(move || {
                for message in to_write {
                    if transport::write(&mut writer, &message).is_err() {
                        return;
                    }
                }
            })
            .ok();
        thread::Builder::new()
            .name("dap-read".into())
            .spawn(move || {
                let mut reader = BufReader::new(reader);
                while let Ok(Some(message)) = transport::read(&mut reader) {
                    if let Some(message) = classify(message)
                        && read.send(message).is_err()
                    {
                        return;
                    }
                }
                let _ = read.send(Incoming::Closed);
            })
            .ok();
        Self {
            outgoing,
            incoming,
            seq: 0,
            child,
        }
    }

    /// Sends request `command`; its response names the returned number.
    pub(crate) fn request(&mut self, command: &str, arguments: Value) -> Result<u64, Error> {
        self.seq += 1;
        let seq = self.seq;
        self.outgoing
            .try_send(
                json!({"seq": seq, "type": "request", "command": command, "arguments": arguments}),
            )
            .map_err(|error| match error {
                TrySendError::Full(_) => Error::Busy,
                TrySendError::Disconnected(_) => Error::Stopped,
            })?;
        Ok(seq)
    }

    /// Refuses a request the adapter made that OFA does not handle.
    pub(crate) fn refuse(&mut self, request: u64, command: &str) {
        self.seq += 1;
        let _ = self.outgoing.try_send(json!({
            "seq": self.seq, "type": "response", "request_seq": request,
            "success": false, "command": command, "message": "Not supported by OFA"
        }));
    }

    pub(crate) fn try_recv(&self) -> Option<Incoming> {
        match self.incoming.try_recv() {
            Ok(message) => Some(message),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Incoming::Closed),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            thread::Builder::new()
                .name("dap-reap".into())
                .spawn(move || {
                    let _ = child.kill();
                    let _ = child.wait();
                })
                .ok();
        }
    }
}
