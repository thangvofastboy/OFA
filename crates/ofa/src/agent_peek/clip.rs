//! A screen cut down to what a tile shows. The text is untrusted: control
//! characters go, and the rows and bytes are bounded.
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) const MAX_ROWS: usize = 16;
pub(super) const MAX_BYTES: usize = 2 * 1024;
/// How many rows an input box holds between its borders, and may have below.
const MAX_BOX_ROWS: usize = 8;
const MAX_FOOTER_ROWS: usize = 3;

/// A pane's last rows.
#[cfg_attr(not(test), allow(dead_code))] // T2/T3 show these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Peek {
    /// A hash of `rows`, so it changes only when they do. The daemon's own
    /// revision does not move with output.
    pub(crate) rev: u64,
    pub(crate) rows: Vec<String>,
}

pub(super) fn clip(text: &str) -> Peek {
    let mut rows: Vec<String> = text
        .lines()
        .map(|line| {
            let line: String = line
                .chars()
                .map(|c| if c == '\t' { ' ' } else { c })
                .filter(|c| !c.is_control())
                .collect();
            line.trim_end().to_owned()
        })
        .filter(|line| !line.is_empty())
        .collect();
    if let Some(start) = input_box(&rows) {
        rows.truncate(start);
    }

    // Newest rows first, until a bound is met. A newest row too long on its
    // own is cut rather than leaving nothing.
    let mut left = MAX_BYTES;
    let mut kept = Vec::new();
    for mut row in rows.into_iter().rev().take(MAX_ROWS) {
        if row.len() > left {
            if !kept.is_empty() {
                break;
            }
            let end = (0..=left).rev().find(|end| row.is_char_boundary(*end));
            row.truncate(end.unwrap_or(0));
        }
        left -= row.len();
        kept.push(row);
    }
    kept.reverse();

    let mut hasher = DefaultHasher::new();
    kept.hash(&mut hasher);
    Peek {
        rev: hasher.finish(),
        rows: kept,
    }
}

/// Where a trailing input box (Claude's) starts: two borders near the end
/// around a prompt, with at most a few hint rows below. A box that asks
/// something, such as a numbered choice, is not one and stays.
fn input_box(rows: &[String]) -> Option<usize> {
    let lowest = rows.len().saturating_sub(MAX_FOOTER_ROWS + 1);
    let bottom = (lowest..rows.len()).rev().find(|&i| border(&rows[i]))?;
    let highest = bottom.saturating_sub(MAX_BOX_ROWS + 1);
    let top = (highest..bottom).rev().find(|&i| border(&rows[i]))?;
    (top + 1 < bottom && prompt(&rows[top + 1])).then_some(top)
}

fn box_drawing(c: char) -> bool {
    ('\u{2500}'..='\u{257f}').contains(&c)
}

/// A row that is mostly lines, starting with one; a rule may carry a label.
fn border(row: &str) -> bool {
    let row = row.trim_start();
    let lines = row.chars().filter(|c| box_drawing(*c)).count();
    row.starts_with(box_drawing) && lines * 2 > row.chars().count()
}

fn prompt(row: &str) -> bool {
    let inside = row.trim_start_matches(|c: char| c.is_whitespace() || box_drawing(c));
    let Some(typed) = inside.strip_prefix(['>', '\u{276f}']) else {
        return false;
    };
    let typed = typed.trim_start();
    let number = typed.trim_start_matches(|c: char| c.is_ascii_digit());
    !(number.len() < typed.len() && number.starts_with('.'))
}
