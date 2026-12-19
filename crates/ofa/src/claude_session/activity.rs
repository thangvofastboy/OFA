// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-gpui/src/chat/view/rail/activity.rs. Changes: built from
// Claude Code's transcript instead of ACP activity events; ordering and caps kept.
//! What a Claude Code session does beside its conversation, read from the
//! end of its transcript: the plan of its latest `TodoWrite`, the sub-agents
//! and background shells it started and how they ended, and the files its
//! edits touched, its sub-agents' included.
//!
//! Checked on this machine's transcripts (Claude Code 2.1.x, 2026-12-10):
//! - A sub-agent is an `Agent` (older versions: `Task`) `tool_use`. In the
//!   foreground its `tool_result` arrives when it ends. In the background
//!   the result arrives at once, its `toolUseResult.status` saying
//!   `async_launched` (`teammate_spawned` for a teammate), and its end is a
//!   `<task-notification>` naming its `<tool-use-id>` (older: only the
//!   `<task-id>` the result gave) and a `<status>` (`completed`, `failed`,
//!   `killed`, `stopped`), written as a `queue-operation` line's `content`
//!   and again as a user message.
//! - A background shell is a `Bash` `tool_use` with `run_in_background`; its
//!   result carries `toolUseResult.backgroundTaskId` at once, and its end is
//!   a notification the same way.
//! - A sub-agent's own lines sit in `<session>/subagents/agent-<id>.jsonl`
//!   (older versions: `isSidechain` lines of the session's file). Only their
//!   edits count here; their plans and shells are their own.
//!
//! Other programs' files with no contract: a line that does not parse or has
//! another shape is skipped, so an unknown format yields empty lists, never
//! an error. Text is cleaned of control characters and clipped; only labels,
//! paths, states and times leave this module.
use super::{
    Result,
    locate::{self, Located},
};
use crate::notifications::safe_text;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cmp::Reverse,
    collections::HashMap,
    path::{Path, PathBuf},
};

/// The end of the session's own transcript read on every refresh.
pub(crate) const TAIL: u64 = 1024 * 1024;
/// The end of each sub-agent's transcript read, for its edits.
const SUB_AGENT_TAIL: u64 = 256 * 1024;
/// The sub-agent transcripts read, newest first.
pub(super) const MAX_SUB_AGENT_FILES: usize = 4;
/// Entries of the sub-agents folder looked at; the newest are kept among
/// all of them, whatever order the folder lists them in.
pub(super) const MAX_SUB_AGENT_ENTRIES: usize = 4096;
/// Changed files kept, newest first.
pub(crate) const MAX_FILES: usize = 50;
/// Sub-agents, shells and plan steps kept, each.
pub(crate) const MAX_ITEMS: usize = 50;
/// Characters of one label, plan step or path kept.
const MAX_TEXT: usize = 120;
/// Characters of the whole plan kept.
const MAX_PLAN_CHARS: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StepStatus {
    Completed,
    InProgress,
    Pending,
}

/// One item of the plan, as the agent wrote it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Step {
    pub(crate) status: StepStatus,
    pub(crate) text: String,
}

/// How a sub-agent or shell stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Done,
    Failed,
    Running,
    /// Killed or stopped, by the user or the agent.
    Stopped,
}

/// A sub-agent or background shell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Job {
    /// When it ended, in Unix seconds, when it did and the line said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) ended: Option<i64>,
    /// A sub-agent's description, or a shell's command's first line.
    pub(crate) label: String,
    /// When it started, in Unix seconds, when the line said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) started: Option<i64>,
    pub(crate) state: State,
}

impl Job {
    /// How long it ran, or has run by `now`, in seconds.
    pub(crate) fn elapsed(&self, now: i64) -> Option<i64> {
        let end = match self.state {
            State::Running => now,
            State::Done | State::Failed | State::Stopped => self.ended?,
        };
        Some(end.saturating_sub(self.started?).max(0))
    }
}

/// What the session does beside its conversation. Jobs list what runs in
/// the order it started, then what ended, most recent first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Activity {
    /// Relative to the session's folder when inside it, newest first.
    pub(crate) changed_files: Vec<String>,
    pub(crate) plan: Vec<Step>,
    pub(crate) shells: Vec<Job>,
    pub(crate) sub_agents: Vec<Job>,
}

impl Activity {
    pub(crate) fn plan_done(&self) -> usize {
        self.plan
            .iter()
            .filter(|step| step.status == StepStatus::Completed)
            .count()
    }
}

/// A duration as a short label: `45s`, `12m`, `2h 05m`.
pub(crate) fn elapsed(seconds: i64) -> String {
    match seconds {
        i64::MIN..60 => format!("{}s", seconds.max(0)),
        60..3_600 => format!("{}m", seconds / 60),
        _ => format!("{}h {:02}m", seconds / 3_600, seconds % 3_600 / 60),
    }
}

/// How many of `jobs` still run.
pub(crate) fn running(jobs: &[Job]) -> usize {
    jobs.iter()
        .filter(|job| job.state == State::Running)
        .count()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Shell,
    SubAgent,
}

#[derive(Deserialize)]
struct Line {
    /// A `queue-operation` line's text.
    content: Option<Value>,
    cwd: Option<String>,
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    message: Option<Body>,
    timestamp: Option<String>,
    #[serde(rename = "toolUseResult")]
    result: Option<Value>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
struct Body {
    content: Option<Value>,
}

/// `text`'s first line, cleaned and clipped to `limit` characters.
fn clean(text: &str, limit: usize) -> String {
    safe_text(text.lines().next().unwrap_or_default(), limit)
        .trim()
        .to_owned()
}

/// The text between `<tag>` and `</tag>` in `text`.
fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(text[start..end].trim())
}

fn seconds(timestamp: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(timestamp)
        .ok()
        .map(|at| at.timestamp())
}

/// The file an editing tool wrote to.
fn edited<'a>(name: &str, input: &'a Value) -> Option<&'a str> {
    match name {
        "Edit" | "MultiEdit" | "Write" => input["file_path"].as_str(),
        "NotebookEdit" => input["notebook_path"].as_str(),
        _ => None,
    }
}

#[derive(Default)]
struct Parser {
    activity: Activity,
    /// Each changed file, by when it last changed: its time, then the order
    /// of the line, for lines that give none.
    files: HashMap<String, (Option<i64>, u64)>,
    /// Each job, by the `tool_use` id that started it and by the task id its
    /// result named.
    jobs: HashMap<String, (Kind, usize)>,
    lines: u64,
}

impl Parser {
    /// Takes in a transcript's whole lines; `sub_agent` for a sub-agent's own.
    fn feed(&mut self, bytes: &[u8], sub_agent: bool) {
        for line in bytes.split(|b| *b == b'\n') {
            if let Ok(line) = serde_json::from_slice::<Line>(line) {
                self.line(line, sub_agent);
            }
        }
    }

    fn line(&mut self, line: Line, sub_agent: bool) {
        self.lines += 1;
        let Line {
            content,
            cwd,
            sidechain,
            message,
            timestamp,
            result,
            kind,
        } = line;
        let at = timestamp.as_deref().and_then(seconds);
        let sidechain = sidechain || sub_agent;
        if kind.as_deref() == Some("queue-operation") {
            if let Some(Value::String(text)) = &content
                && !sidechain
            {
                self.notification(text, at);
            }
            return;
        }
        let Some(content) = message.and_then(|body| body.content) else {
            return;
        };
        match (kind.as_deref(), content) {
            (Some("assistant"), Value::Array(blocks)) => {
                for block in &blocks {
                    if block["type"].as_str() == Some("tool_use") {
                        self.tool_use(block, sidechain, cwd.as_deref(), at);
                    }
                }
            }
            (Some("user"), _) if sidechain => {}
            (Some("user"), Value::String(text)) => self.notification(&text, at),
            (Some("user"), Value::Array(blocks)) => {
                for block in &blocks {
                    match block["type"].as_str() {
                        Some("tool_result") => self.tool_result(block, result.as_ref(), at),
                        Some("text") => {
                            if let Some(text) = block["text"].as_str() {
                                self.notification(text, at);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn tool_use(&mut self, block: &Value, sidechain: bool, cwd: Option<&str>, at: Option<i64>) {
        let name = block["name"].as_str().unwrap_or_default();
        let input = &block["input"];
        if let Some(path) = edited(name, input) {
            self.changed(path, cwd, at);
        }
        if sidechain {
            return;
        }
        let id = block["id"].as_str();
        match name {
            "Agent" | "Task" => {
                let label = input["description"]
                    .as_str()
                    .or_else(|| input["subagent_type"].as_str())
                    .unwrap_or_default();
                self.start(Kind::SubAgent, label, id, at);
            }
            "Bash" if input["run_in_background"].as_bool() == Some(true) => {
                let label = input["command"].as_str().unwrap_or_default();
                self.start(Kind::Shell, label, id, at);
            }
            "TodoWrite" => self.plan(input),
            _ => {}
        }
    }

    fn changed(&mut self, path: &str, cwd: Option<&str>, at: Option<i64>) {
        // Shown relative to the session's folder, so the file name survives
        // a narrow column.
        let shown = cwd
            .and_then(|cwd| Path::new(path).strip_prefix(cwd).ok())
            .filter(|relative| !relative.as_os_str().is_empty())
            .map_or_else(
                || path.to_owned(),
                |relative| relative.to_string_lossy().into_owned(),
            );
        let shown = clean(&shown, MAX_TEXT);
        if shown.is_empty() {
            return;
        }
        // Sub-agents' files are read after the session's: keep the latest.
        let when = (at, self.lines);
        self.files
            .entry(shown)
            .and_modify(|last| *last = (*last).max(when))
            .or_insert(when);
    }

    fn start(&mut self, kind: Kind, label: &str, id: Option<&str>, at: Option<i64>) {
        let jobs = self.jobs_mut(kind);
        jobs.push(Job {
            ended: None,
            label: clean(label, MAX_TEXT),
            started: at,
            state: State::Running,
        });
        let index = jobs.len() - 1;
        if let Some(id) = id {
            self.jobs.insert(id.to_owned(), (kind, index));
        }
    }

    fn jobs_mut(&mut self, kind: Kind) -> &mut Vec<Job> {
        match kind {
            Kind::Shell => &mut self.activity.shells,
            Kind::SubAgent => &mut self.activity.sub_agents,
        }
    }

    fn end(&mut self, (kind, index): (Kind, usize), state: State, at: Option<i64>) {
        if let Some(job) = self.jobs_mut(kind).get_mut(index)
            && job.state == State::Running
        {
            job.state = state;
            job.ended = at;
        }
    }

    fn tool_result(&mut self, block: &Value, result: Option<&Value>, at: Option<i64>) {
        let Some(&job) = block["tool_use_id"]
            .as_str()
            .and_then(|id| self.jobs.get(id))
        else {
            return;
        };
        let result = result.unwrap_or(&Value::Null);
        // Its end is a later notification naming this task.
        let task = result["agentId"]
            .as_str()
            .or_else(|| result["backgroundTaskId"].as_str());
        if let Some(task) = task {
            self.jobs.insert(task.to_owned(), job);
        }
        let launched = matches!(
            result["status"].as_str(),
            Some("async_launched" | "teammate_spawned")
        ) || result["backgroundTaskId"].is_string();
        if block["is_error"].as_bool() == Some(true) {
            self.end(job, State::Failed, at);
        } else if !launched {
            self.end(job, State::Done, at);
        }
    }

    /// Ends the jobs the `<task-notification>`s in `text` name.
    fn notification(&mut self, text: &str, at: Option<i64>) {
        for part in text.split("<task-notification>").skip(1) {
            let job = ["tool-use-id", "task-id"]
                .iter()
                .find_map(|tag| between(part, tag).and_then(|id| self.jobs.get(id)))
                .copied();
            let state = match between(part, "status") {
                Some("completed") => State::Done,
                Some("failed") => State::Failed,
                Some("killed" | "stopped") => State::Stopped,
                _ => continue,
            };
            if let Some(job) = job {
                self.end(job, state, at);
            }
        }
    }

    fn plan(&mut self, input: &Value) {
        let Some(todos) = input["todos"].as_array() else {
            return;
        };
        let mut budget = MAX_PLAN_CHARS;
        self.activity.plan = todos
            .iter()
            .take(MAX_ITEMS)
            .filter_map(|todo| {
                let status = match todo["status"].as_str()? {
                    "completed" => StepStatus::Completed,
                    "in_progress" => StepStatus::InProgress,
                    "pending" => StepStatus::Pending,
                    _ => return None,
                };
                let text = clean(todo["content"].as_str()?, MAX_TEXT.min(budget));
                budget = budget.saturating_sub(text.chars().count());
                // Past the plan's budget a step's text is empty: leave it out.
                (!text.is_empty()).then_some(Step { status, text })
            })
            .collect();
    }

    fn finish(self) -> Activity {
        let Self {
            mut activity,
            files,
            ..
        } = self;
        let mut files: Vec<_> = files.into_iter().collect();
        files.sort_by_key(|(_, when)| Reverse(*when));
        activity.changed_files = files
            .into_iter()
            .take(MAX_FILES)
            .map(|(path, _)| path)
            .collect();
        activity.shells = ordered(activity.shells);
        activity.sub_agents = ordered(activity.sub_agents);
        activity
    }
}

/// What runs in the order it started, then what ended, most recent first,
/// capped.
fn ordered(jobs: Vec<Job>) -> Vec<Job> {
    let (mut running, mut ended): (Vec<_>, Vec<_>) = jobs
        .into_iter()
        .partition(|job| job.state == State::Running);
    // Started later first, so jobs with the same end, or none, keep that.
    ended.reverse();
    ended.sort_by_key(|job| Reverse(job.ended));
    running.extend(ended);
    running.truncate(MAX_ITEMS);
    running
}

/// The activity in the end of a session's transcript.
#[cfg(test)]
pub(crate) fn parse(bytes: &[u8]) -> Activity {
    let mut parser = Parser::default();
    parser.feed(bytes, false);
    parser.finish()
}

/// Whether `path` is a folder itself, not a link to one elsewhere.
fn is_own_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// The newest sub-agent transcripts beside `transcript`, newest first.
pub(super) fn sub_agent_files(transcript: &Path) -> Vec<PathBuf> {
    let session = transcript.with_extension("");
    let folder = session.join("subagents");
    if !is_own_dir(&session) || !is_own_dir(&folder) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    // At most `MAX_SUB_AGENT_FILES + 1` kept while looking, newest first.
    let mut newest: Vec<(std::time::SystemTime, PathBuf)> =
        Vec::with_capacity(MAX_SUB_AGENT_FILES + 1);
    for entry in entries.flatten().take(MAX_SUB_AGENT_ENTRIES) {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("agent-")
            || !name.ends_with(".jsonl")
            || !entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            continue;
        }
        let Some(modified) = entry.metadata().ok().and_then(|meta| meta.modified().ok()) else {
            continue;
        };
        if newest.len() == MAX_SUB_AGENT_FILES
            && newest.last().is_some_and(|(oldest, _)| modified <= *oldest)
        {
            continue;
        }
        let at = newest.partition_point(|(kept, _)| *kept >= modified);
        newest.insert(at, (modified, entry.path()));
        newest.truncate(MAX_SUB_AGENT_FILES);
    }
    newest.into_iter().map(|(_, path)| path).collect()
}

/// Reads the end of `located`'s transcript and of its newest sub-agents'.
/// Blocking: off the UI thread only. A sub-agent file that cannot be read
/// is skipped.
pub(crate) fn read(located: &Located) -> Result<Activity> {
    let mut parser = Parser::default();
    parser.feed(&locate::tail(&located.transcript, TAIL)?, false);
    for file in sub_agent_files(&located.transcript) {
        if let Ok(bytes) = locate::tail(&file, SUB_AGENT_TAIL) {
            parser.feed(&bytes, true);
        }
    }
    Ok(parser.finish())
}
