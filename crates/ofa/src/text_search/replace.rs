//! Replace in Files: the search's matches rewritten with a replacement,
//! in each file as a whole, or on one line. A file is written through a
//! file beside it that replaces it, keeping its permissions, and only when
//! its text changed. Files the caller names as busy, such as ones open with
//! unsaved edits, are left alone. Blocking: run it on the background
//! executor.
use super::{Error, MAX_THREADS, read};
use regex::bytes::{NoExpand, Regex};
use std::{
    borrow::Cow,
    collections::HashSet,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

/// Files rewritten by one Replace All at most.
const MAX_FILES: usize = 20_000;

/// What each match becomes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Replacement {
    pub(crate) text: String,
    /// `$1` and `${name}` name the regex's groups; plain text is taken as
    /// it is.
    pub(crate) expand: bool,
}

impl Replacement {
    /// `bytes` with every match of `regex` replaced, and how many there
    /// were.
    fn apply<'a>(&self, regex: &Regex, bytes: &'a [u8]) -> (Cow<'a, [u8]>, usize) {
        let count = regex.find_iter(bytes).count();
        if count == 0 {
            return (Cow::Borrowed(bytes), 0);
        }
        let replaced = match self.expand {
            true => regex.replace_all(bytes, self.text.as_bytes()),
            false => regex.replace_all(bytes, NoExpand(self.text.as_bytes())),
        };
        (replaced, count)
    }

    /// What one matched text becomes, for the preview.
    pub(crate) fn preview(&self, regex: &Regex, matched: &str) -> String {
        let (replaced, _) = self.apply(regex, matched.as_bytes());
        String::from_utf8_lossy(&replaced).into_owned()
    }
}

/// A regex that matches nothing still matches empty text everywhere, and
/// replacing it would write between every character.
fn usable(regex: &Regex) -> Result<(), Error> {
    match regex.is_match(b"") {
        true => Err(Error::EmptyMatch),
        false => Ok(()),
    }
}

/// What a Replace All did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Replaced {
    pub(crate) files: usize,
    pub(crate) matches: usize,
    /// Files holding matches that were left alone, as busy.
    pub(crate) skipped: Vec<String>,
    /// Files that could not be written.
    pub(crate) failed: Vec<String>,
}

/// Replaces every match of `regex` in `files`, relative to `root`, on
/// several threads, leaving `busy` ones alone, until `cancelled`.
pub(crate) fn replace_all(
    root: &Path,
    files: &[&str],
    regex: &Regex,
    replacement: &Replacement,
    busy: &HashSet<String>,
    cancelled: &AtomicBool,
) -> Result<Replaced, Error> {
    usable(regex)?;
    let next = AtomicUsize::new(0);
    let written = AtomicUsize::new(0);
    let report = Mutex::new(Replaced::default());
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(1, MAX_THREADS);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    if cancelled.load(Ordering::Relaxed)
                        || written.load(Ordering::Relaxed) >= MAX_FILES
                    {
                        return;
                    }
                    let file = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&path) = files.get(file) else {
                        return;
                    };
                    let full = root.join(path);
                    let Some((_, bytes)) = read(&full) else {
                        continue;
                    };
                    let (replaced, count) = replacement.apply(regex, &bytes);
                    if count == 0 || *replaced == *bytes {
                        continue;
                    }
                    let result = match busy.contains(path) {
                        true => None,
                        false => Some(crate::code_view::write(&full, &replaced)),
                    };
                    let Ok(mut done) = report.lock() else {
                        return;
                    };
                    match result {
                        None => done.skipped.push(path.to_owned()),
                        Some(Ok(())) => {
                            written.fetch_add(1, Ordering::Relaxed);
                            done.files += 1;
                            done.matches += count;
                        }
                        Some(Err(_)) => done.failed.push(path.to_owned()),
                    }
                }
            });
        }
    });
    let mut done = report.into_inner().unwrap_or_default();
    done.skipped.sort();
    done.failed.sort();
    Ok(done)
}

/// Replaces the matches of `regex` on 1-based line `line` of the file at
/// `path`, and how many there were. A line that no longer matches, as when
/// the file changed since the search, is refused.
pub(crate) fn replace_line(
    path: &Path,
    line: u32,
    regex: &Regex,
    replacement: &Replacement,
) -> Result<usize, Error> {
    usable(regex)?;
    let (_, bytes) = read(path).ok_or(Error::Moved)?;
    let row = usize::try_from(line.saturating_sub(1)).map_err(|_| Error::Moved)?;
    let start = match row {
        0 => 0,
        row => {
            bytes
                .iter()
                .enumerate()
                .filter(|(_, byte)| **byte == b'\n')
                .nth(row - 1)
                .ok_or(Error::Moved)?
                .0
                + 1
        }
    };
    let end = bytes[start..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(bytes.len(), |at| start + at);
    let (replaced, count) = replacement.apply(regex, &bytes[start..end]);
    if count == 0 {
        return Err(Error::Moved);
    }
    let mut out = Vec::with_capacity(bytes.len() + replaced.len());
    out.extend_from_slice(&bytes[..start]);
    out.extend_from_slice(&replaced);
    out.extend_from_slice(&bytes[end..]);
    crate::code_view::write(path, &out).map_err(|source| Error::Write {
        path: path.to_owned(),
        source,
    })?;
    Ok(count)
}
