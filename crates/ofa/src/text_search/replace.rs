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
/// The original text kept to undo a Replace All, in all; past it the
/// change has no undo but its checkpoint.
const MAX_UNDO_BYTES: usize = 64 << 20;

/// A fingerprint of a file's text, to tell whether it is still what a
/// replacement wrote.
fn fingerprint(bytes: &[u8]) -> (usize, u64) {
    use std::hash::{DefaultHasher, Hasher};
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    (bytes.len(), hasher.finish())
}

/// One file a Replace All rewrote: its text before, and the fingerprint
/// of what it wrote.
#[derive(Debug, PartialEq, Eq)]
struct Rewritten {
    path: std::path::PathBuf,
    original: Vec<u8>,
    written: (usize, u64),
}

/// What undoes a Replace All: each file it rewrote, as it was.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Undo {
    files: Vec<Rewritten>,
}

/// What an undo did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Undone {
    pub(crate) restored: usize,
    /// Files changed again since the replacement, left as they are now.
    pub(crate) changed: Vec<String>,
    pub(crate) failed: Vec<String>,
}

impl Undo {
    pub(crate) fn len(&self) -> usize {
        self.files.len()
    }

    /// The original text it keeps, in bytes.
    pub(crate) fn bytes(&self) -> usize {
        self.files.iter().map(|file| file.original.len()).sum()
    }

    /// Writes each file back as it was before the replacement, unless it
    /// changed since, so later edits are never lost. Paths in the result
    /// are relative to `root`. Blocking.
    pub(crate) fn apply(&self, root: &Path) -> Undone {
        let mut undone = Undone::default();
        for file in &self.files {
            let name = file
                .path
                .strip_prefix(root)
                .unwrap_or(&file.path)
                .to_string_lossy()
                .into_owned();
            let now = std::fs::read(&file.path)
                .ok()
                .map(|bytes| fingerprint(&bytes));
            if now != Some(file.written) {
                undone.changed.push(name);
                continue;
            }
            match crate::code_view::write(&file.path, &file.original) {
                Ok(()) => undone.restored += 1,
                Err(_) => undone.failed.push(name),
            }
        }
        undone.changed.sort();
        undone.failed.sort();
        undone
    }
}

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
    /// What undoes it, unless the files it rewrote were too large to keep.
    pub(crate) undo: Option<Undo>,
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
    let report = Mutex::new(Replaced {
        undo: Some(Undo::default()),
        ..Replaced::default()
    });
    let kept = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(1, MAX_THREADS);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                // Folders already checked to be real, not links that could
                // point outside the checkout.
                let mut real = HashSet::new();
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
                    if !crate::code_index::real_folders(root, path, &mut real) {
                        continue;
                    }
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
                            let total =
                                kept.fetch_add(bytes.len(), Ordering::Relaxed) + bytes.len();
                            match (total <= MAX_UNDO_BYTES, done.undo.as_mut()) {
                                (true, Some(undo)) => undo.files.push(Rewritten {
                                    written: fingerprint(&replaced),
                                    path: full,
                                    original: bytes,
                                }),
                                _ => done.undo = None,
                            }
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
    if let Some(undo) = done.undo.as_mut() {
        undo.files.sort_by(|a, b| a.path.cmp(&b.path));
    }
    Ok(done)
}

/// Replaces the matches of `regex` on 1-based line `line` of the file at
/// `path`: how many there were, and what undoes it. A line that no longer
/// matches, as when the file changed since the search, is refused.
pub(crate) fn replace_line(
    path: &Path,
    line: u32,
    regex: &Regex,
    replacement: &Replacement,
) -> Result<(usize, Undo), Error> {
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
    let undo = Undo {
        files: vec![Rewritten {
            path: path.to_owned(),
            written: fingerprint(&out),
            original: bytes,
        }],
    };
    Ok((count, undo))
}
