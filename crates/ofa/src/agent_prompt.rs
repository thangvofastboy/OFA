// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-client/src/herdr/prompt.rs
// and crates/sheprd-remote-control/src/web/prompt.rs. Changes: keys are Herdr key codes sent
// as pane input events, refusals are a typed error, typed words must be one line.

//! The question a terminal agent waits on, read from its screen: Claude
//! Code's multiple-choice questions and permission prompts and Codex's
//! approvals all draw a numbered menu with a marker on the highlighted
//! choice. Pure: the caller reads the screen's text and sends the input.
//!
//! The screen is untrusted. Lines, choices and the question are bounded,
//! and nothing in them is ever run or followed. An answer names the whole
//! question it was shown and its choice, and the caller reads the screen
//! again first, so a question that changed meanwhile, even one offering the
//! same choices, is never answered blind.

use crate::i18n::tr;
use herdr_client::protocol::{
    ClientKeyCode, ClientKeyKind, ClientPaneInputEvent, PaneSurfaceFrame,
};
use serde::{Deserialize, Serialize};

mod tabs;

/// Lines above the menu kept as its question.
const MAX_CONTEXT: usize = 8;
/// Choices a menu may have; more is not a prompt.
const MAX_CHOICES: usize = 12;
/// Characters kept of one line.
const MAX_LINE: usize = 400;
/// The longest typed answer, in bytes.
pub(crate) const MAX_TEXT: usize = 4 * 1024;
/// What marks the highlighted choice: Claude Code's `❯`, Codex's `›`.
const MARKERS: [char; 3] = ['❯', '›', '>'];

/// Why an answer was refused.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The question or the choice on screen is not the one shown.
    #[error("{}", tr("The question changed; look again."))]
    Changed,
    /// The choice takes words and none, or not one line of them, came.
    #[error("{}", tr("This choice needs one line of words."))]
    NeedsWords,
}

/// A numbered menu waiting on the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Prompt {
    /// What it asks, top to bottom: the question and what it is about,
    /// such as the command a permission prompt shows.
    pub(crate) question: Vec<String>,
    pub(crate) choices: Vec<Choice>,
    /// The highlighted choice's index in `choices`.
    pub(crate) selected: usize,
    /// Where this menu sits among several questions asked at once; `None`
    /// for a lone question or a permission prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) step: Option<Step>,
    /// Seconds until Claude Code continues on its own, when its screen
    /// counts down ("auto-continue in 12s · any key to stay"). Shown only:
    /// no key is ever sent to stay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) auto_continue_secs: Option<u32>,
}

/// One of several questions Claude Code asks at once behind a tab bar
/// (`←  ☐ Color  ☐ Size  ✔ Submit  →`), or the review screen after them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Step {
    /// The shown question's place, from 1; `None` on the review screen or
    /// when the screen does not tell which tab is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) index: Option<usize>,
    /// How many questions there are, the Submit tab not counted.
    pub(crate) total: usize,
    /// The shown question's tab label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) header: Option<String>,
    /// The review screen whose choices submit or cancel every answer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) review: bool,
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

/// An answer as the person picked it from the question they were shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Choose {
    /// The question as it was shown, every line: another approval with the
    /// same choices has another command in it.
    pub(crate) question: Vec<String>,
    /// The choice's number and label as they were shown.
    pub(crate) number: u32,
    pub(crate) label: String,
    /// The words for a choice that takes them.
    #[serde(default)]
    pub(crate) text: Option<String>,
}

/// What answering takes: keys alone, or moving to a choice that takes
/// words, the words, then Enter.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Plan {
    Keys(Vec<ClientKeyCode>),
    Words {
        moves: Vec<ClientKeyCode>,
        text: String,
    },
    /// One question of several: the moves, then Enter in a message of its
    /// own, the only Enter (Claude Code moves on to the next question by
    /// itself). Separate messages are a best effort to keep Enter out of the
    /// input the moves are read in; nothing here proves the agent reads them
    /// apart.
    Step {
        moves: Vec<ClientKeyCode>,
    },
    /// The choice that takes words on one question of several: the moves,
    /// the words and Enter, each in a message of its own.
    StepWords {
        moves: Vec<ClientKeyCode>,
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
    let mut run = vec![numbered.get(start)?];
    for entry in numbered.get(start + 1..).unwrap_or_default() {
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
            let detail = lines
                .get(entry.line + 1..end)
                .unwrap_or_default()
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
        .collect::<Vec<_>>();
    let above = lines.get(..run.first()?.line).unwrap_or_default();
    Some(Prompt {
        question: question(above),
        step: tabs::step(above, &choices),
        // Only below the menu: a countdown quoted in the agent's output above
        // it is not Claude Code's own.
        auto_continue_secs: lines
            .get(run.last()?.line + 1..)
            .unwrap_or_default()
            .iter()
            .find_map(|line| auto_continue(line)),
        choices,
        selected: *selected,
    })
}

/// The menu pane `pane_id` of `surface` waits on, read from the cells the
/// window holds for it; `None` when the surface lacks the pane or it shows
/// no menu. The window keeps the focused tab's surface whatever it draws, so
/// this reads a pane a chat hides too.
pub(crate) fn on_surface(surface: &PaneSurfaceFrame, pane_id: &str) -> Option<Prompt> {
    let pane = surface.panes.iter().find(|pane| pane.pane_id == pane_id)?;
    let frame = crate::remote::crop(&surface.frame, pane.inner_rect);
    read(&crate::window::explain::screen_text(&frame))
}

/// The keys that move the highlight from `prompt`'s choice to `target`'s
/// index and take it.
pub(crate) fn keys_to(prompt: &Prompt, target: usize) -> Vec<ClientKeyCode> {
    let (key, steps) = if target >= prompt.selected {
        (ClientKeyCode::Down, target - prompt.selected)
    } else {
        (ClientKeyCode::Up, prompt.selected - target)
    };
    let mut keys = vec![key; steps];
    keys.push(ClientKeyCode::Enter);
    keys
}

/// How to answer `prompt`, on screen now, with `request`; refused when the
/// question or the choice is not the one that was shown.
pub(crate) fn plan(prompt: &Prompt, request: Choose) -> Result<Plan, Error> {
    if prompt.question != request.question {
        return Err(Error::Changed);
    }
    let index = prompt
        .choices
        .iter()
        .position(|choice| choice.number == request.number && choice.label == request.label)
        .ok_or(Error::Changed)?;
    let mut keys = keys_to(prompt, index);
    if !prompt.choices.get(index).is_some_and(|choice| choice.text) {
        if prompt.step.is_some() {
            keys.pop();
            return Ok(Plan::Step { moves: keys });
        }
        return Ok(Plan::Keys(keys));
    }
    // One line only: a newline typed into the agent would answer early.
    let text = request
        .text
        .filter(|text| {
            !text.trim().is_empty() && text.len() <= MAX_TEXT && !text.chars().any(char::is_control)
        })
        .ok_or(Error::NeedsWords)?;
    keys.pop();
    if prompt.step.is_some() {
        return Ok(Plan::StepWords { moves: keys, text });
    }
    Ok(Plan::Words { moves: keys, text })
}

/// The pane input messages that carry out `plan`, in order. A typed answer's
/// Enter goes in a message of its own, so the words are not read with it as
/// one paste.
pub(crate) fn messages(plan: Plan) -> Vec<Vec<ClientPaneInputEvent>> {
    match plan {
        Plan::Keys(keys) => vec![keys.into_iter().map(press).collect()],
        Plan::Words { moves, text } => {
            let mut typed: Vec<ClientPaneInputEvent> = moves.into_iter().map(press).collect();
            typed.push(ClientPaneInputEvent::TextCommit(text));
            vec![typed, vec![press(ClientKeyCode::Enter)]]
        }
        Plan::StepWords { moves, text } => {
            let moves: Vec<ClientPaneInputEvent> = moves.into_iter().map(press).collect();
            let mut sent = Vec::new();
            if !moves.is_empty() {
                sent.push(moves);
            }
            sent.push(vec![ClientPaneInputEvent::TextCommit(text)]);
            sent.push(vec![press(ClientKeyCode::Enter)]);
            sent
        }
        Plan::Step { moves } => {
            let moves: Vec<ClientPaneInputEvent> = moves.into_iter().map(press).collect();
            let enter = vec![press(ClientKeyCode::Enter)];
            if moves.is_empty() {
                vec![enter]
            } else {
                vec![moves, enter]
            }
        }
    }
}

/// The seconds in Claude Code's countdown line, "auto-continue in 12s".
fn auto_continue(line: &str) -> Option<u32> {
    let (_, after) = line.split_once("auto-continue in ")?;
    let digits = after.find(|c: char| !c.is_ascii_digit())?;
    if after.get(digits..)?.starts_with('s') {
        after.get(..digits)?.parse().ok().filter(|secs| *secs > 0)
    } else {
        None
    }
}

/// A plain press of `code`, as the keyboard sends it.
fn press(code: ClientKeyCode) -> ClientPaneInputEvent {
    ClientPaneInputEvent::Key {
        code,
        modifiers: 0,
        kind: ClientKeyKind::Press,
        repeat_count: 1,
        shifted_codepoint: None,
        generated_text: None,
        tracks_release: false,
        physical_key_id: None,
        windows_record: None,
    }
}

/// The lines just above the menu, back to a rule or a gap after text.
fn question(above: &[&str]) -> Vec<String> {
    let mut kept = Vec::new();
    for line in above.iter().rev() {
        let trimmed = line.trim();
        if rule(line) || kept.len() >= MAX_CONTEXT {
            break;
        }
        // A countdown changes every second; in the question it would make
        // every answer look like one to a changed question.
        if auto_continue(line).is_some() {
            continue;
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

fn numbered(index: usize, line: &str) -> Option<Numbered<'_>> {
    let trimmed = line.trim_start();
    let (marked, rest) = match trimmed.strip_prefix(MARKERS) {
        Some(rest) => (true, rest.trim_start()),
        None => (false, trimmed),
    };
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let number = rest.get(..digits)?.parse().ok()?;
    let label = rest.get(digits..)?.strip_prefix(". ")?.trim();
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
