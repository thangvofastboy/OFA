//! Claude Code's several questions at once: a tab bar above the menu, one
//! chip per question and a last Submit tab, as in
//! `←  ☐ Color  ☒ Size  ✔ Submit  →`. Answering a question moves to the
//! next by itself; after the last comes a review screen whose menu submits
//! or cancels every answer.
//!
//! The highlighted tab is drawn in reverse video, which the screen's text
//! does not keep. Claude Code moves forward one question per answer, so the
//! shown question is taken to be the first one not yet answered; when every
//! question is answered and the review screen is not shown, the person went
//! back to one and which is not known.

use super::{Choice, Step, rule};

/// Lines above a menu searched for its tab bar.
const MAX_ABOVE: usize = 32;
/// Questions Claude Code asks at once; a longer bar is not one.
const MAX_QUESTIONS: usize = 8;
/// What a tab's chip starts with: unanswered, answered, and Submit's tick.
const CHIPS: [char; 5] = ['☐', '☒', '☑', '✔', '✓'];
const UNANSWERED: char = '☐';

/// Where the menu below `above` sits among several questions, when a tab
/// bar is drawn above it.
pub(super) fn step(above: &[&str], choices: &[Choice]) -> Option<Step> {
    let mut near = above
        .iter()
        .rev()
        .take(MAX_ABOVE)
        .take_while(|line| !rule(line));
    let tabs = near.find_map(|line| bar(line))?;
    let questions: Vec<&(char, &str)> = tabs
        .iter()
        .filter(|(_, label)| !label.eq_ignore_ascii_case("submit"))
        .collect();
    if questions.is_empty() || questions.len() > MAX_QUESTIONS {
        return None;
    }
    let review = choices
        .iter()
        .any(|choice| choice.label.starts_with("Submit answers"))
        || above
            .iter()
            .rev()
            .take(MAX_ABOVE)
            .any(|line| line.trim() == "Review your answers");
    let shown = (!review)
        .then(|| questions.iter().position(|(chip, _)| *chip == UNANSWERED))
        .flatten();
    Some(Step {
        index: shown.map(|index| index + 1),
        total: questions.len(),
        header: shown
            .and_then(|index| questions.get(index))
            .map(|(_, label)| super::clip(label)),
        review,
    })
}

/// The chips of a tab bar line: each chip's mark and label.
fn bar(line: &str) -> Option<Vec<(char, &str)>> {
    let inner = line.trim().strip_prefix('←')?.strip_suffix('→')?;
    let mut tabs = Vec::new();
    let mut rest = inner.trim_start();
    while let Some(chip) = rest.chars().next() {
        if !CHIPS.contains(&chip) {
            return None;
        }
        let after = rest.get(chip.len_utf8()..)?;
        let end = after.find(CHIPS).unwrap_or(after.len());
        let label = after.get(..end)?.trim();
        if label.is_empty() {
            return None;
        }
        tabs.push((chip, label));
        rest = after.get(end..)?;
    }
    (!tabs.is_empty()).then_some(tabs)
}
