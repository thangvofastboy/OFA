//! What an `Edit`, `MultiEdit` or `Write` tool call changed, as the chat
//! shows it under the tool's row: removed lines red, added lines green.
//!
//! The input is the transcript's, so untrusted: each line is cleaned of
//! control and direction characters and clipped, at most [`MAX_LINES`]
//! lines and [`MAX_CHARS`] characters are kept, and nothing is run. An edit
//! larger than that shows its counts only; a `Write` shows its first lines.
//! The lines are the edit's own strings with their common first and last
//! lines left out, not a diff against the file.
use crate::notifications::unsafe_char;
use serde_json::Value;

/// Changed lines kept.
pub(crate) const MAX_LINES: usize = 40;
/// Characters kept across every line.
pub(crate) const MAX_CHARS: usize = 2048;
/// Characters of one line kept.
const MAX_LINE: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    Added,
    Removed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Diff {
    pub(crate) added: usize,
    /// Lines were left out of `lines`.
    pub(crate) clipped: bool,
    /// What is shown; empty when an edit is larger than the bounds.
    pub(crate) lines: Vec<(Sign, String)>,
    pub(crate) removed: usize,
}

impl Diff {
    /// The change `name` made with `input`, for the tools that edit a file.
    pub(crate) fn of(name: &str, input: &Value) -> Option<Self> {
        let mut diff = Self::default();
        let mut chars = 0;
        match name {
            "Edit" => diff.edit(input, &mut chars)?,
            "MultiEdit" => {
                for edit in input["edits"].as_array()? {
                    diff.edit(edit, &mut chars)?;
                }
            }
            "Write" => {
                for line in input["content"].as_str()?.lines() {
                    diff.push(Sign::Added, line, &mut chars);
                }
                return Some(diff);
            }
            _ => return None,
        }
        // Part of an edit reads wrong: past the bounds, only the counts show.
        if diff.clipped {
            diff.lines.clear();
        }
        Some(diff)
    }

    fn edit(&mut self, input: &Value, chars: &mut usize) -> Option<()> {
        let old: Vec<&str> = input["old_string"].as_str()?.lines().collect();
        let new: Vec<&str> = input["new_string"].as_str()?.lines().collect();
        let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let last = old[first..]
            .iter()
            .rev()
            .zip(new[first..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        for line in &old[first..old.len() - last] {
            self.push(Sign::Removed, line, chars);
        }
        for line in &new[first..new.len() - last] {
            self.push(Sign::Added, line, chars);
        }
        Some(())
    }

    fn push(&mut self, sign: Sign, line: &str, chars: &mut usize) {
        match sign {
            Sign::Added => self.added += 1,
            Sign::Removed => self.removed += 1,
        }
        if self.lines.len() >= MAX_LINES || *chars >= MAX_CHARS {
            self.clipped = true;
            return;
        }
        let text: String = line
            .chars()
            .map(|c| if c == '\t' { ' ' } else { c })
            .filter(|c| !unsafe_char(*c))
            .take(MAX_LINE.min(MAX_CHARS - *chars))
            .collect();
        *chars += text.chars().count();
        self.lines.push((sign, text));
    }
}
