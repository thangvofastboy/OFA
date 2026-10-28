//! A debug session's bookkeeping: the adapter's connection, where the
//! program stands (starting, running, or stopped on a line), the requests
//! waiting on the adapter, and what it reported: the stopped thread's
//! frames, the top frame's variables, and the program's output. It turns
//! what the adapter sends into what the window should do, so the window
//! only routes. Everything kept is bounded; adapter text is untrusted.
use super::{
    Error,
    connection::{Connection, Incoming},
    launch::Launch,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    path::{Path, PathBuf},
};

/// Output lines kept, frames and variables listed.
const MAX_OUTPUT: usize = 2_000;
const MAX_FRAMES: usize = 64;
const MAX_VARIABLES: usize = 200;
/// Characters of a variable's value or an output line kept.
const MAX_TEXT: usize = 500;
/// Messages handled each tick.
const DRAIN: usize = 256;

fn bounded(text: &str) -> String {
    text.chars()
        .filter(|&c| c == '\t' || !crate::notifications::unsafe_char(c))
        .take(MAX_TEXT)
        .collect()
}

/// Where the program stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Starting,
    Running,
    Stopped { thread: i64, reason: String },
    Ended,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) path: Option<PathBuf>,
    /// 1-based.
    pub(crate) line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Variable {
    pub(crate) name: String,
    pub(crate) value: String,
}

/// What a request was for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pending {
    Initialize,
    Launch,
    Breakpoints,
    Done,
    StackTrace,
    Scopes,
    Variables,
    Control,
}

/// What the window should do after a tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    /// The program stopped here: show the file at the line.
    Show { path: PathBuf, line: u32 },
    /// It runs again, or ended: no line is current.
    Resumed,
}

pub(crate) struct Session {
    connection: Connection,
    launch: Launch,
    pub(crate) phase: Phase,
    pending: HashMap<u64, Pending>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) variables: Vec<Variable>,
}

/// The window's debugger: the session, if one runs, the breakpoints, which
/// outlive sessions, and the last session's output.
#[derive(Default)]
pub(crate) struct Debugger {
    pub(crate) session: Option<Session>,
    /// 1-based lines, by file.
    pub(crate) breakpoints: BTreeMap<PathBuf, BTreeSet<u32>>,
    pub(crate) output: VecDeque<String>,
    pub(crate) error: Option<String>,
}

impl Session {
    /// Starts a session for `launch` over `connection`.
    pub(crate) fn start(mut connection: Connection, launch: Launch) -> Result<Self, Error> {
        let id = connection.request(
            "initialize",
            json!({
                "clientID": "ofa", "clientName": "OFA", "adapterID": launch.adapter.kind,
                "linesStartAt1": true, "columnsStartAt1": true, "pathFormat": "path",
                "supportsRunInTerminalRequest": false
            }),
        )?;
        Ok(Self {
            connection,
            launch,
            phase: Phase::Starting,
            pending: HashMap::from([(id, Pending::Initialize)]),
            frames: Vec::new(),
            variables: Vec::new(),
        })
    }

    pub(crate) fn name(&self) -> &str {
        &self.launch.name
    }

    fn ask(&mut self, command: &str, arguments: Value, pending: Pending) {
        if let Ok(id) = self.connection.request(command, arguments) {
            self.pending.insert(id, pending);
        }
    }

    /// Sends `file`'s breakpoints, replacing the ones it had.
    pub(crate) fn send_breakpoints(&mut self, file: &Path, lines: &BTreeSet<u32>) {
        let breakpoints: Vec<Value> = lines.iter().map(|line| json!({"line": line})).collect();
        self.ask(
            "setBreakpoints",
            json!({"source": {"path": file}, "breakpoints": breakpoints}),
            Pending::Breakpoints,
        );
    }

    fn thread(&self) -> Option<i64> {
        match &self.phase {
            Phase::Stopped { thread, .. } => Some(*thread),
            _ => None,
        }
    }

    /// Continue, or one of the steps, on the stopped thread.
    pub(crate) fn control(&mut self, command: &'static str) {
        let Some(thread) = self.thread() else {
            return;
        };
        self.ask(command, json!({"threadId": thread}), Pending::Control);
        self.phase = Phase::Running;
        self.frames.clear();
        self.variables.clear();
    }

    pub(crate) fn stop(&mut self) {
        self.ask(
            "disconnect",
            json!({"terminateDebuggee": true}),
            Pending::Control,
        );
    }

    /// The variables of frame `id`, as when it is picked in the panel.
    pub(crate) fn inspect(&mut self, frame: i64) {
        self.ask("scopes", json!({"frameId": frame}), Pending::Scopes);
    }

    /// Handles what the adapter sent; what the window should do.
    pub(crate) fn poll(
        &mut self,
        breakpoints: &BTreeMap<PathBuf, BTreeSet<u32>>,
        output: &mut VecDeque<String>,
    ) -> Vec<Effect> {
        let mut effects = Vec::new();
        for _ in 0..DRAIN {
            let Some(message) = self.connection.try_recv() else {
                break;
            };
            match message {
                Incoming::Response {
                    request,
                    success,
                    body,
                    message,
                } => {
                    let Some(pending) = self.pending.remove(&request) else {
                        continue;
                    };
                    if !success {
                        if let Some(message) = message {
                            push(output, &format!("! {message}"));
                        }
                        if matches!(pending, Pending::Launch | Pending::Initialize) {
                            self.phase = Phase::Ended;
                            effects.push(Effect::Resumed);
                        }
                        continue;
                    }
                    self.answered(pending, &body, &mut effects);
                }
                Incoming::Event { event, body } => match event.as_str() {
                    "initialized" => {
                        for (file, lines) in breakpoints {
                            self.send_breakpoints(file, lines);
                        }
                        self.ask("configurationDone", json!({}), Pending::Done);
                        self.phase = Phase::Running;
                    }
                    "stopped" => {
                        let thread = body.get("threadId").and_then(Value::as_i64).unwrap_or(1);
                        let reason = body
                            .get("reason")
                            .and_then(Value::as_str)
                            .map(bounded)
                            .unwrap_or_default();
                        self.phase = Phase::Stopped { thread, reason };
                        self.ask(
                            "stackTrace",
                            json!({"threadId": thread, "startFrame": 0, "levels": MAX_FRAMES}),
                            Pending::StackTrace,
                        );
                    }
                    "continued" => {
                        self.phase = Phase::Running;
                        self.frames.clear();
                        self.variables.clear();
                        effects.push(Effect::Resumed);
                    }
                    "output" => {
                        let category = body.get("category").and_then(Value::as_str);
                        if category != Some("telemetry")
                            && let Some(text) = body.get("output").and_then(Value::as_str)
                        {
                            for line in text.lines() {
                                push(output, line);
                            }
                        }
                    }
                    "terminated" | "exited" => {
                        self.phase = Phase::Ended;
                        effects.push(Effect::Resumed);
                    }
                    _ => {}
                },
                Incoming::Request { seq, command } => self.connection.refuse(seq, &command),
                Incoming::Closed => {
                    self.phase = Phase::Ended;
                    effects.push(Effect::Resumed);
                    break;
                }
            }
        }
        effects
    }

    fn answered(&mut self, pending: Pending, body: &Value, effects: &mut Vec<Effect>) {
        match pending {
            Pending::Initialize => {
                let arguments = self.launch.arguments.clone();
                self.ask("launch", arguments, Pending::Launch);
            }
            Pending::StackTrace => {
                self.frames = body
                    .get("stackFrames")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .take(MAX_FRAMES)
                    .filter_map(|frame| {
                        Some(Frame {
                            id: frame.get("id")?.as_i64()?,
                            name: bounded(frame.get("name")?.as_str()?),
                            path: frame
                                .pointer("/source/path")
                                .and_then(Value::as_str)
                                .map(PathBuf::from)
                                .filter(|path| path.is_absolute()),
                            line: u32::try_from(frame.get("line")?.as_u64()?).ok()?,
                        })
                    })
                    .collect();
                if let Some(top) = self.frames.first().cloned() {
                    self.inspect(top.id);
                    if let Some(path) = top.path {
                        effects.push(Effect::Show {
                            path,
                            line: top.line,
                        });
                    }
                }
            }
            Pending::Scopes => {
                // The first cheap scope: the locals.
                let reference = body
                    .get("scopes")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .find(|scope| scope.get("expensive").and_then(Value::as_bool) != Some(true))
                    .and_then(|scope| scope.get("variablesReference")?.as_i64());
                if let Some(reference) = reference.filter(|reference| *reference > 0) {
                    self.ask(
                        "variables",
                        json!({"variablesReference": reference}),
                        Pending::Variables,
                    );
                }
            }
            Pending::Variables => {
                self.variables = body
                    .get("variables")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .take(MAX_VARIABLES)
                    .filter_map(|variable| {
                        Some(Variable {
                            name: bounded(variable.get("name")?.as_str()?),
                            value: bounded(variable.get("value")?.as_str().unwrap_or("")),
                        })
                    })
                    .collect();
            }
            Pending::Launch | Pending::Breakpoints | Pending::Done | Pending::Control => {}
        }
    }
}

fn push(output: &mut VecDeque<String>, line: &str) {
    output.push_back(bounded(line));
    while output.len() > MAX_OUTPUT {
        output.pop_front();
    }
}

impl Debugger {
    /// Turns the breakpoint on 1-based `line` of `file` on or off, sending
    /// the file's breakpoints to a running session.
    pub(crate) fn toggle(&mut self, file: &Path, line: u32) {
        let lines = self.breakpoints.entry(file.to_owned()).or_default();
        if !lines.remove(&line) {
            lines.insert(line);
        }
        let lines = lines.clone();
        if lines.is_empty() {
            self.breakpoints.remove(file);
        }
        if let Some(session) = &mut self.session {
            session.send_breakpoints(file, &lines);
        }
    }

    /// The breakpoints of `file`, 1-based.
    pub(crate) fn lines_of(&self, file: &Path) -> BTreeSet<u32> {
        self.breakpoints.get(file).cloned().unwrap_or_default()
    }

    /// Handles what the session's adapter sent, ending a session that ended.
    pub(crate) fn poll(&mut self) -> Vec<Effect> {
        let Some(session) = &mut self.session else {
            return Vec::new();
        };
        let effects = session.poll(&self.breakpoints, &mut self.output);
        if session.phase == Phase::Ended {
            self.session = None;
        }
        effects
    }
}

#[cfg(test)]
mod tests;
