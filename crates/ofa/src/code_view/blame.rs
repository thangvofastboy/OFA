//! Who last changed each line of a file, and in which commit, as `git blame`
//! tells it for the file on disk. Read off the UI thread when blame is
//! turned on and again whenever the file on disk changes; the editor only
//! shows it while its text is the file's, so a line never carries another
//! line's commit. Commit text is untrusted and cleaned like a review's.
use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};

/// Lines blamed at most; a longer file is not blamed.
pub(crate) const MAX_LINES: usize = 50_000;
/// `git blame` prints a line or two per source line, and each commit once.
const MAX_OUTPUT: usize = 32 << 20;
const TIMEOUT: Duration = Duration::from_secs(20);
/// The hash Git gives lines not committed yet.
const UNCOMMITTED: &str = "0000000000000000000000000000000000000000";

/// The commit a line came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Commit {
    pub(crate) hash: String,
    pub(crate) author: String,
    /// The author's address, without its angle brackets.
    pub(crate) mail: String,
    /// Unix seconds, as the author's clock had it.
    pub(crate) time: i64,
    pub(crate) summary: String,
}

impl Commit {
    /// Whether the line is only in the working tree.
    pub(crate) fn uncommitted(&self) -> bool {
        self.hash == UNCOMMITTED
    }

    pub(crate) fn short(&self) -> &str {
        &self.hash[..self.hash.len().min(7)]
    }
}

/// Each line's commit, by its place in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Blame {
    commits: Vec<Commit>,
    lines: Vec<u32>,
}

impl Blame {
    /// The commit of 0-based line `row`.
    pub(crate) fn line(&self, row: usize) -> Option<&Commit> {
        self.commits.get(*self.lines.get(row)? as usize)
    }

    /// Whether `row` starts a run of lines from one commit, where its
    /// annotation is written; the rest of the run leaves it out.
    pub(crate) fn starts_run(&self, row: usize) -> bool {
        row == 0 || self.lines.get(row) != self.lines.get(row - 1)
    }

    pub(crate) fn len(&self) -> usize {
        self.lines.len()
    }
}

/// Untrusted text without control or direction-override characters.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|&c| !crate::notifications::unsafe_char(c))
        .collect()
}

fn is_hash(word: &str) -> bool {
    word.len() == 40 && word.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The lines `git blame --porcelain` printed: a header naming each line's
/// commit and place, the commit's fields the first time it appears, then
/// the line itself after a tab.
pub(crate) fn parse(text: &str) -> Blame {
    let mut blame = Blame::default();
    let mut known: HashMap<String, u32> = HashMap::new();
    let mut current: Option<u32> = None;
    for line in text.lines() {
        if line.starts_with('\t') {
            if let Some(commit) = current {
                blame.lines.push(commit);
            }
            if blame.lines.len() >= MAX_LINES {
                break;
            }
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if is_hash(key) {
            let next = blame.commits.len() as u32;
            let index = *known.entry(key.to_owned()).or_insert_with(|| next);
            if index == next {
                blame.commits.push(Commit {
                    hash: key.to_owned(),
                    author: String::new(),
                    mail: String::new(),
                    time: 0,
                    summary: String::new(),
                });
            }
            current = Some(index);
            continue;
        }
        let Some(commit) = current.and_then(|index| blame.commits.get_mut(index as usize)) else {
            continue;
        };
        match key {
            "author" => commit.author = clean(value),
            "author-mail" => {
                commit.mail = clean(value.trim_start_matches('<').trim_end_matches('>'));
            }
            "author-time" => commit.time = value.parse().unwrap_or(0),
            "summary" => commit.summary = clean(value),
            _ => {}
        }
    }
    blame
}

/// Bytes of a commit message read for a hover.
const MAX_MESSAGE: usize = 16 << 10;

/// Commit `hash`'s whole message, of the repository holding the file at
/// `path`, each line cleaned and the whole bounded. Blocking: it runs Git.
pub(crate) fn message(path: &Path, hash: &str) -> crate::Result<String> {
    let folder = path.parent().and_then(Path::to_str);
    let (Some(folder), true) = (folder, is_hash(hash)) else {
        return Err(crate::Error::CodeView(super::Error::NotBlamed));
    };
    let bytes = crate::git::git_bytes(
        folder,
        &[
            "show",
            "--no-patch",
            "--no-color",
            "--format=%B",
            hash,
            "--",
        ],
        "read a commit's message",
        Instant::now() + TIMEOUT,
        &|| false,
        MAX_MESSAGE,
    )
    .or_else(|error| match error {
        // A longer message is cut, not refused.
        crate::Error::PrSize => Ok(Vec::new()),
        error => Err(error),
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<String> = text.trim_end().lines().map(clean).collect();
    Ok(lines.join("\n"))
}

/// Blames the file at `path` as it is on disk. Blocking: it runs Git.
pub(crate) fn read(path: &Path) -> crate::Result<Blame> {
    let (Some(folder), Some(name)) = (
        path.parent().and_then(Path::to_str),
        path.file_name().and_then(|name| name.to_str()),
    ) else {
        return Err(crate::Error::CodeView(super::Error::NotBlamed));
    };
    let bytes = crate::git::git_bytes(
        folder,
        &["blame", "--porcelain", "--", name],
        "blame the file",
        Instant::now() + TIMEOUT,
        &|| false,
        MAX_OUTPUT,
    )?;
    Ok(parse(&String::from_utf8_lossy(&bytes)))
}

/// Blames `path`, relative to the checkout at `checkout`, as it is in
/// commit `revision`, or in the working tree when that is `None`. Blocking:
/// it runs Git.
pub(crate) fn read_at(checkout: &str, revision: Option<&str>, path: &str) -> crate::Result<Blame> {
    let mut args = vec!["blame", "--porcelain"];
    args.extend(revision);
    args.extend(["--", path]);
    let bytes = crate::git::git_bytes(
        checkout,
        &args,
        "blame the file",
        Instant::now() + TIMEOUT,
        &|| false,
        MAX_OUTPUT,
    )?;
    Ok(parse(&String::from_utf8_lossy(&bytes)))
}

#[cfg(test)]
pub(crate) mod tests;
