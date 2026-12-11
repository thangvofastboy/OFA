//! The question a terminal agent waits on, read from its screen: Claude
//! Code's multiple-choice questions and permission prompts and Codex's
//! approvals all draw a numbered menu with a marker on the highlighted
//! choice. Pure: the caller reads the screen's text and moves the
//! highlight with keys.

use herdr_client::protocol::{ClientKeyCode, ClientKeyKind, ClientPaneInputEvent};
use serde::{Deserialize, Serialize};

/// Lines above the menu kept as its question.
const MAX_CONTEXT: usize = 8;
/// Choices a menu may have; more is not a prompt.
const MAX_CHOICES: usize = 12;
/// Characters kept of one line.
const MAX_LINE: usize = 400;
/// The longest typed answer.
const MAX_TEXT: usize = 4 * 1024;
/// What marks the highlighted choice: Claude Code's `❯`, Codex's `›`.
const MARKERS: [char; 3] = ['❯', '›', '>'];

/// A numbered menu waiting on the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Prompt {
    /// What it asks, top to bottom: the question and what it is about,
    /// such as the command a permission prompt shows.
    pub(crate) question: Vec<String>,
    pub(crate) choices: Vec<Choice>,
    /// The highlighted choice's index in `choices`.
    pub(crate) selected: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Choice {
    /// The number the menu shows.
    pub(crate) number: u32,
    pub(crate) label: String,
    /// What the menu says under it, if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) detail: Option<String>,
    /// It takes typed words: highlighted, what is typed goes in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) text: bool,
}

/// Request payload naming the exact question snapshot and choice to pick.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(Serialize))]
#[serde(deny_unknown_fields)]
pub(crate) struct Choose {
    /// The question as shown, every line: another approval with the same
    /// choices has another command in it.
    pub(crate) question: Vec<String>,
    /// The choice's number and label as shown.
    pub(crate) number: u32,
    pub(crate) label: String,
    /// The words for a choice that takes them.
    #[serde(default)]
    pub(crate) text: Option<String>,
}

/// What answering takes: keys alone, or moving to a choice that takes words,
/// pasting the words, then Enter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Plan {
    Keys(Vec<&'static str>),
    Words {
        moves: Vec<&'static str>,
        text: String,
    },
}

/// One numbered line: where its number starts, the number, the label, and
/// whether the marker is on it.
struct Numbered<'a> {
    line: usize,
    column: usize,
    number: u32,
    label: &'a str,
    marked: bool,
}

/// The menu at the bottom of `screen`, when there is one: a run numbered
/// from 1 with exactly one choice marked. A numbered list in an answer has
/// no marker, so it is never taken for a menu.
pub(crate) fn read(screen: &str) -> Option<Prompt> {
    let lines: Vec<&str> = screen.lines().map(unboxed).collect();
    let numbered: Vec<Numbered> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| numbered(index, line))
        .collect();
    // The last run that counts up from 1.
    let start = numbered.iter().rposition(|entry| entry.number == 1)?;
    let mut run = vec![&numbered[start]];
    for entry in &numbered[start + 1..] {
        if entry.number != run.last()?.number + 1 || run.len() >= MAX_CHOICES {
            break;
        }
        run.push(entry);
    }
    let marked: Vec<usize> = run
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| entry.marked.then_some(index))
        .collect();
    let [selected] = marked.as_slice() else {
        return None;
    };
    let choices = run
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let end = run.get(index + 1).map_or(lines.len(), |next| next.line);
            let detail = lines[entry.line + 1..end]
                .iter()
                .take_while(|line| indent(line) > entry.column && !rule(line))
                .map(|line| line.trim())
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            Choice {
                number: entry.number,
                label: clip(entry.label),
                text: entry.label.starts_with("Type something"),
                detail: (!detail.is_empty()).then(|| clip(&detail)),
            }
        })
        .collect();
    Some(Prompt {
        question: question(&lines[..run[0].line]),
        choices,
        selected: *selected,
    })
}

/// The keys that move the highlight from `prompt`'s choice to `target`'s
/// index and take it.
pub(crate) fn keys_to(prompt: &Prompt, target: usize) -> Vec<&'static str> {
    let (key, steps) = if target >= prompt.selected {
        ("down", target - prompt.selected)
    } else {
        ("up", prompt.selected - target)
    };
    let mut keys = vec![key; steps];
    keys.push("enter");
    keys
}

/// Why an attempt to plan answering a prompt was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PlanError {
    #[error("the question changed; look again")]
    Changed,
    #[error("this choice needs words")]
    MissingWords,
}

/// How to answer `prompt`, on screen now, with `request`; refused when the
/// question or the choice is not the one shown, or typed words are missing.
pub(crate) fn plan(prompt: &Prompt, request: Choose) -> Result<Plan, PlanError> {
    if prompt.question != request.question {
        return Err(PlanError::Changed);
    }
    let index = prompt
        .choices
        .iter()
        .position(|choice| choice.number == request.number && choice.label == request.label)
        .ok_or(PlanError::Changed)?;
    let mut keys = keys_to(prompt, index);
    if !prompt.choices[index].text {
        return Ok(Plan::Keys(keys));
    }
    let text = request
        .text
        .filter(|text| {
            !text.trim().is_empty()
                && text.len() <= MAX_TEXT
                && !text.chars().any(crate::notifications::unsafe_char)
        })
        .ok_or(PlanError::MissingWords)?;
    keys.pop();
    Ok(Plan::Words { moves: keys, text })
}

/// Turns a [`Plan`] into pane input events for `send_input`.
pub(crate) fn plan_events(plan: Plan) -> Vec<ClientPaneInputEvent> {
    let mut events = Vec::new();
    match plan {
        Plan::Keys(keys) => {
            for key in keys {
                if let Some(event) = key_event(key) {
                    events.push(event);
                }
            }
        }
        Plan::Words { moves, text } => {
            for key in moves {
                if let Some(event) = key_event(key) {
                    events.push(event);
                }
            }
            events.push(ClientPaneInputEvent::Paste(text));
            events.push(crate::menu::enter_key());
        }
    }
    events
}

fn key_event(name: &str) -> Option<ClientPaneInputEvent> {
    let code = match name {
        "up" => ClientKeyCode::Up,
        "down" => ClientKeyCode::Down,
        "enter" => return Some(crate::menu::enter_key()),
        _ => return None,
    };
    Some(ClientPaneInputEvent::Key {
        code,
        modifiers: 0,
        kind: ClientKeyKind::Press,
        repeat_count: 1,
        shifted_codepoint: None,
        generated_text: None,
        tracks_release: false,
        physical_key_id: None,
        windows_record: None,
    })
}

/// The lines just above the menu, back to a rule or a gap after text.
fn question(above: &[&str]) -> Vec<String> {
    let mut kept = Vec::new();
    for line in above.iter().rev() {
        let trimmed = line.trim();
        if rule(line) || kept.len() >= MAX_CONTEXT {
            break;
        }
        if trimmed.is_empty() {
            if kept.is_empty() {
                continue;
            }
            // A gap ends the question once it has a few lines; a framed
            // permission prompt's command sits between gaps of its own.
            if kept.len() >= 4 {
                break;
            }
            continue;
        }
        kept.push(clip(
            trimmed.trim_start_matches(['☐', '☒', '✔', '│']).trim(),
        ));
    }
    kept.reverse();
    kept.retain(|line| !line.is_empty());
    kept
}

fn numbered<'a>(index: usize, line: &'a str) -> Option<Numbered<'a>> {
    let trimmed = line.trim_start();
    let (marked, rest) = match trimmed.strip_prefix(MARKERS) {
        Some(rest) => (true, rest.trim_start()),
        None => (false, trimmed),
    };
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let number = rest[..digits].parse().ok()?;
    let label = rest[digits..].strip_prefix(". ")?.trim();
    if label.is_empty() {
        return None;
    }
    Some(Numbered {
        line: index,
        column: line.len() - rest.len(),
        number,
        label,
        marked,
    })
}

/// A line without the box a framed prompt draws around it.
fn unboxed(line: &str) -> &str {
    let line = line.trim_end();
    let line = line.strip_suffix('│').unwrap_or(line).trim_end();
    match line.trim_start().strip_prefix('│') {
        Some(rest) => rest,
        None => line,
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// A horizontal rule or a box's edge.
fn rule(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.chars().count() >= 3
        && trimmed
            .chars()
            .all(|c| "─━═╭╮╰╯-".contains(c) || c.is_whitespace())
}

fn clip(text: &str) -> String {
    text.chars().take(MAX_LINE).collect()
}

#[cfg(test)]
mod tests;
