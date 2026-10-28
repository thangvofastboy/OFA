//! What a code tab's text changed since the file's last commit, line by
//! line, for the gutter's change marks: the committed text is read once
//! with `git show`, and the text as edited is compared with it in the
//! background after each pause in typing, with Myers' algorithm, bounded
//! so a rewrite of a whole file gives up rather than stalls.
use std::{
    ops::Range,
    path::Path,
    time::{Duration, Instant},
};

/// Edits the comparison looks for at most; past them it gives up.
const MAX_EDITS: usize = 4_000;
/// The committed text read at most.
const MAX_BASE: usize = 8 << 20;
const TIMEOUT: Duration = Duration::from_secs(10);

/// One changed stretch: lines of the committed text, and of the text now,
/// 0-based and half-open. An empty `old` was added, an empty `new` deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hunk {
    pub(crate) old: Range<usize>,
    pub(crate) new: Range<usize>,
}

/// How a hunk shows in the gutter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Added,
    Modified,
    /// Lines were deleted just above this one.
    Deleted,
}

impl Hunk {
    pub(crate) fn mark(&self) -> Mark {
        match (self.old.is_empty(), self.new.is_empty()) {
            (true, _) => Mark::Added,
            (false, true) => Mark::Deleted,
            (false, false) => Mark::Modified,
        }
    }

    /// Whether the hunk marks line `line` of the text now.
    pub(crate) fn marks(&self, line: usize) -> bool {
        match self.new.is_empty() {
            true => line == self.new.start,
            false => self.new.contains(&line),
        }
    }
}

/// The text's lines, as the buffer counts them: a final line break ends
/// one more, empty line.
fn lines(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

/// The hunks that turn `old` into `new`, or `None` when they differ by
/// more than [`MAX_EDITS`] lines.
pub(crate) fn hunks(old: &str, new: &str) -> Option<Vec<Hunk>> {
    let (a, b) = (lines(old), lines(new));
    // Lines alike at both ends need no search.
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a_mid, b_mid) = (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix]);
    let mut found = myers(a_mid, b_mid)?;
    for hunk in &mut found {
        hunk.old = hunk.old.start + prefix..hunk.old.end + prefix;
        hunk.new = hunk.new.start + prefix..hunk.new.end + prefix;
    }
    Some(found)
}

/// Myers' shortest edit script between `a` and `b`, as hunks.
fn myers(a: &[&str], b: &[&str]) -> Option<Vec<Hunk>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    if n == 0 && m == 0 {
        return Some(Vec::new());
    }
    let max = (n + m) as usize;
    let limit = max.min(MAX_EDITS);
    let offset = max as isize;
    let mut v = vec![0isize; 2 * max + 2];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    'search: for d in 0..=limit as isize {
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let index = (k + offset) as usize;
            let mut x = if k == -d || (k != d && v[index - 1] < v[index + 1]) {
                v[index + 1]
            } else {
                v[index - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[index] = x;
            if x >= n && y >= m {
                found = Some(d);
                break 'search;
            }
            k += 2;
        }
    }
    let depth = found?;
    // Walk back through the trace, collecting each step's edit.
    let mut edits: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..=depth).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let index = (k + offset) as usize;
        let down = k == -d || (k != d && v[index - 1] < v[index + 1]);
        let previous = if down { k + 1 } else { k - 1 };
        let start_x = v[(previous + offset) as usize];
        let start_y = start_x - previous;
        while x > start_x && y > start_y {
            x -= 1;
            y -= 1;
        }
        if down {
            edits.push((None, Some((y - 1) as usize)));
        } else {
            edits.push((Some((x - 1) as usize), None));
        }
        x = start_x;
        y = start_y;
    }
    edits.reverse();
    // Runs of edits with no unchanged line between them are one hunk.
    let mut hunks: Vec<Hunk> = Vec::new();
    let (mut old_at, mut new_at) = (0usize, 0usize);
    let mut edits = edits.into_iter().peekable();
    while let Some(&(removed, added)) = edits.peek() {
        let (old_line, new_line) = match (removed, added) {
            (Some(old), _) => (old, new_at + (old - old_at)),
            (None, Some(new)) => (old_at + (new - new_at), new),
            (None, None) => break,
        };
        let mut hunk = Hunk {
            old: old_line..old_line,
            new: new_line..new_line,
        };
        while let Some(&(removed, added)) = edits.peek() {
            match (removed, added) {
                (Some(old), _) if old == hunk.old.end => hunk.old.end += 1,
                (None, Some(new)) if new == hunk.new.end => hunk.new.end += 1,
                _ => break,
            }
            edits.next();
        }
        old_at = hunk.old.end;
        new_at = hunk.new.end;
        hunks.push(hunk);
    }
    Some(hunks)
}

/// The file at `path` as its last commit has it, or `None` when it is not
/// in one. Blocking: it runs Git.
pub(crate) fn committed(path: &Path) -> Option<String> {
    let folder = path.parent()?.to_str()?;
    let name = path.file_name()?.to_str()?;
    let spec = format!("HEAD:./{name}");
    let bytes = crate::git::git_bytes(
        folder,
        &["show", "--no-textconv", &spec],
        "read a file's last commit",
        Instant::now() + TIMEOUT,
        &|| false,
        MAX_BASE,
    )
    .ok()?;
    let text = String::from_utf8(bytes).ok()?;
    Some(text.replace("\r\n", "\n"))
}

/// The committed lines `old` of `base`, joined as the text that replaces
/// a hunk when it is reverted.
pub(crate) fn old_text(base: &str, old: &Range<usize>) -> String {
    lines(base)
        .get(old.clone())
        .map(|lines| lines.join("\n"))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
