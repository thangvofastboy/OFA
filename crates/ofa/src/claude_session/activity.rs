//! Bounded tail parse of a Claude Code transcript (`.jsonl`) for live session
//! activity: the latest `TodoWrite` plan, `Task`/`Agent` sub-agents, background
//! `Bash` shells, and unique changed files. Reads untrusted data safely: skips
//! malformed JSON lines, cleans control/bidi characters, and caps every list.

use crate::notifications::unsafe_char;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const MAX_TAIL: u64 = 1024 * 1024;
const MAX_PLAN_ITEMS: usize = 50;
const MAX_WORK_ITEMS: usize = 32;
const MAX_CHANGED_FILES: usize = 50;
const MAX_TEXT: usize = 160;
const MAX_ID: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlanStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlanItem {
    pub content: String,
    pub status: PlanStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WorkStatus {
    Running,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SubAgent {
    pub id: String,
    pub description: String,
    pub status: WorkStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ShellTask {
    pub id: String,
    pub command: String,
    pub status: WorkStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ChangedFile {
    pub path: String,
    pub tool: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Activity {
    pub plan: Vec<PlanItem>,
    pub sub_agents: Vec<SubAgent>,
    pub shells: Vec<ShellTask>,
    pub changed_files: Vec<ChangedFile>,
}

impl Activity {
    pub(crate) fn is_empty(&self) -> bool {
        self.plan.is_empty()
            && self.sub_agents.is_empty()
            && self.shells.is_empty()
            && self.changed_files.is_empty()
    }

    pub(crate) fn plan_progress(&self) -> (usize, usize) {
        let done = self
            .plan
            .iter()
            .filter(|item| item.status == PlanStatus::Completed)
            .count();
        (done, self.plan.len())
    }
}

fn clean(text: &str, limit: usize) -> String {
    let collapsed: String = text
        .chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .filter(|c| !unsafe_char(*c))
        .take(limit + 1)
        .collect();
    let mut out = collapsed.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.chars().count() > limit {
        out = out.chars().take(limit).collect();
        out.push('\u{2026}');
    }
    out
}

fn parse_plan_status(raw: &str) -> PlanStatus {
    match raw {
        "completed" => PlanStatus::Completed,
        "in_progress" => PlanStatus::InProgress,
        _ => PlanStatus::Pending,
    }
}

/// Reads up to the last 1 MiB of `path` (dropping a partial first line if
/// truncated) and extracts activity. Never returns an error to callers.
pub(crate) fn read_tail(path: &Path) -> Activity {
    let Ok(mut file) = File::open(path) else {
        return Activity::default();
    };
    let Ok(meta) = file.metadata() else {
        return Activity::default();
    };
    let len = meta.len();
    let truncated = len > MAX_TAIL;
    if truncated && file.seek(SeekFrom::Start(len - MAX_TAIL)).is_err() {
        return Activity::default();
    }
    let mut buf = Vec::with_capacity(len.min(MAX_TAIL) as usize);
    if file.take(MAX_TAIL).read_to_end(&mut buf).is_err() {
        return Activity::default();
    }
    let text = String::from_utf8_lossy(&buf);
    let slice = if truncated {
        match text.find('\n') {
            Some(at) => &text[at + 1..],
            None => "",
        }
    } else {
        &text
    };
    parse_lines(slice)
}

pub(crate) fn parse_lines(text: &str) -> Activity {
    let mut plan: Vec<PlanItem> = Vec::new();
    let mut sub_agents: Vec<SubAgent> = Vec::new();
    let mut agent_index: HashMap<String, usize> = HashMap::new();
    let mut shells: Vec<ShellTask> = Vec::new();
    let mut shell_index: HashMap<String, usize> = HashMap::new();
    let mut changed_order: Vec<ChangedFile> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(blocks) = value
            .get("message")
            .and_then(|msg| msg.get("content"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for block in blocks {
            match block.get("type").and_then(Value::as_str) {
                Some("tool_use") => {
                    let name = block.get("name").and_then(Value::as_str).unwrap_or("");
                    let id = clean(
                        block.get("id").and_then(Value::as_str).unwrap_or(""),
                        MAX_ID,
                    );
                    let input = block.get("input").unwrap_or(&Value::Null);
                    match name {
                        "TodoWrite" => {
                            if let Some(todos) = input.get("todos").and_then(Value::as_array) {
                                let next: Vec<PlanItem> = todos
                                    .iter()
                                    .take(MAX_PLAN_ITEMS)
                                    .filter_map(|item| {
                                        let content = clean(
                                            item.get("content").and_then(Value::as_str)?,
                                            MAX_TEXT,
                                        );
                                        if content.is_empty() {
                                            return None;
                                        }
                                        let status = item
                                            .get("status")
                                            .and_then(Value::as_str)
                                            .map(parse_plan_status)
                                            .unwrap_or(PlanStatus::Pending);
                                        Some(PlanItem { content, status })
                                    })
                                    .collect();
                                plan = next;
                            }
                        }
                        "Task" | "Agent" => {
                            let desc = input
                                .get("description")
                                .or_else(|| input.get("prompt"))
                                .and_then(Value::as_str)
                                .map(|s| clean(s, MAX_TEXT))
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "Sub-agent".into());
                            let idx = sub_agents.len();
                            sub_agents.push(SubAgent {
                                id: id.clone(),
                                description: desc,
                                status: WorkStatus::Running,
                            });
                            if !id.is_empty() {
                                agent_index.insert(id, idx);
                            }
                        }
                        "Bash"
                            if input.get("run_in_background").and_then(Value::as_bool)
                                == Some(true) =>
                        {
                            let command = input
                                .get("command")
                                .and_then(Value::as_str)
                                .map(|s| clean(s, MAX_TEXT))
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "bash".into());
                            let idx = shells.len();
                            shells.push(ShellTask {
                                id: id.clone(),
                                command,
                                status: WorkStatus::Running,
                            });
                            if !id.is_empty() {
                                shell_index.insert(id, idx);
                            }
                        }
                        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => {
                            let path = input
                                .get("file_path")
                                .or_else(|| input.get("notebook_path"))
                                .and_then(Value::as_str)
                                .map(|s| clean(s, MAX_TEXT))
                                .filter(|s| !s.is_empty());
                            if let Some(path) = path {
                                changed_order.push(ChangedFile {
                                    path,
                                    tool: name.to_owned(),
                                });
                            }
                        }
                        _ => {}
                    }
                }
                Some("tool_result") => {
                    let Some(id) = block.get("tool_use_id").and_then(Value::as_str) else {
                        continue;
                    };
                    let failed = block
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let next = if failed {
                        WorkStatus::Failed
                    } else {
                        WorkStatus::Done
                    };
                    if let Some(&idx) = agent_index.get(id)
                        && let Some(agent) = sub_agents.get_mut(idx)
                    {
                        agent.status = next;
                    }
                    if let Some(&idx) = shell_index.get(id)
                        && let Some(shell) = shells.get_mut(idx)
                    {
                        shell.status = next;
                    }
                }
                _ => {}
            }
        }
    }

    let rank = |status: WorkStatus| match status {
        WorkStatus::Running => 0,
        WorkStatus::Failed => 1,
        WorkStatus::Done => 2,
    };
    sub_agents.reverse();
    sub_agents.sort_by_key(|a| rank(a.status));
    sub_agents.truncate(MAX_WORK_ITEMS);

    shells.reverse();
    shells.sort_by_key(|s| rank(s.status));
    shells.truncate(MAX_WORK_ITEMS);

    let mut seen_paths = HashSet::new();
    let mut changed_files = Vec::new();
    for entry in changed_order.into_iter().rev() {
        if seen_paths.insert(entry.path.clone()) {
            changed_files.push(entry);
            if changed_files.len() >= MAX_CHANGED_FILES {
                break;
            }
        }
    }

    Activity {
        plan,
        sub_agents,
        shells,
        changed_files,
    }
}
