//! A trigram index of a project's text, as Google Code Search and Zoekt
//! keep one: for every three bytes that occur in the project, the files
//! they occur in. A query's own trigrams then name the only files that can
//! hold it, so a search reads those instead of the whole project.
//!
//! The index never makes a search wrong, only faster. ASCII letters are
//! folded to lower case, so it serves a search that ignores case and one
//! that does not; a file that changed since it was read, by its size and
//! time, or that it never saw, is searched as if there were no index; and
//! a query it cannot narrow (a regex, fewer than three bytes, or letters
//! outside ASCII when case is ignored) searches every file. Postings are
//! sorted file numbers, delta-coded as varints, and bounded in all: a
//! project past the bound is indexed in part, the rest searched directly.
//! Blocking: build it on the background executor.
use std::{
    collections::HashMap,
    ops::Range,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::SystemTime,
};

/// File-trigram pairs kept in all, which bounds the index's memory: about
/// one to two bytes each once coded, so some tens of megabytes at most.
const MAX_ENTRIES: usize = 48 << 20;

/// What a file was when it was read: a change to either means the index
/// no longer speaks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    pub(crate) fn of(metadata: &std::fs::Metadata) -> Self {
        Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
        }
    }
}

/// The trigram of three bytes, ASCII letters folded to lower case.
fn trigram(bytes: &[u8]) -> u32 {
    let fold = |byte: u8| u32::from(byte.to_ascii_lowercase());
    (fold(bytes[0]) << 16) | (fold(bytes[1]) << 8) | fold(bytes[2])
}

/// The distinct trigrams of `bytes`, sorted.
pub(super) fn trigrams(bytes: &[u8]) -> Vec<u32> {
    let mut found: Vec<u32> = bytes.windows(3).map(trigram).collect();
    found.sort_unstable();
    found.dedup();
    found
}

pub(super) fn push_varint(bytes: &mut Vec<u8>, mut value: u32) {
    while value >= 0x80 {
        bytes.push((value as u8) | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
}

/// The file numbers coded in `bytes`.
pub(super) fn decode(bytes: &[u8]) -> Vec<u32> {
    let mut files = Vec::new();
    let (mut value, mut shift, mut last) = (0u32, 0, 0u32);
    for byte in bytes {
        value |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            last = last.wrapping_add(value);
            files.push(last);
            value = 0;
            shift = 0;
        } else {
            shift += 7;
        }
    }
    files
}

#[derive(Debug, Default)]
pub(crate) struct TextIndex {
    /// Each indexed file's number, and its stamp when read.
    files: HashMap<String, u32>,
    stamps: Vec<Stamp>,
    /// Each trigram's postings, as a range of `bytes`.
    postings: HashMap<u32, Range<u32>>,
    bytes: Vec<u8>,
}

/// The files a query's trigrams leave, as a bitset over file numbers.
pub(crate) struct Candidates {
    bits: Vec<u64>,
}

impl Candidates {
    fn holds(&self, file: u32) -> bool {
        let file = file as usize;
        self.bits
            .get(file / 64)
            .is_some_and(|word| word & (1 << (file % 64)) != 0)
    }
}

impl TextIndex {
    /// Reads `files`, relative to `root`, on several threads, skipping what
    /// `read` skips, until `cancelled`.
    pub(crate) fn build(root: &Path, files: &[&str], cancelled: &AtomicBool) -> Self {
        let next = AtomicUsize::new(0);
        let entries = AtomicUsize::new(0);
        let read: Mutex<Vec<(usize, Stamp, Vec<u32>)>> = Mutex::new(Vec::new());
        let threads = std::thread::available_parallelism()
            .map_or(4, usize::from)
            .clamp(1, super::MAX_THREADS);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    let mut local = Vec::new();
                    loop {
                        if cancelled.load(Ordering::Relaxed)
                            || entries.load(Ordering::Relaxed) >= MAX_ENTRIES
                        {
                            break;
                        }
                        let file = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = files.get(file) else {
                            break;
                        };
                        let Some((stamp, bytes)) = super::read(&root.join(path)) else {
                            continue;
                        };
                        let found = trigrams(&bytes);
                        entries.fetch_add(found.len(), Ordering::Relaxed);
                        local.push((file, stamp, found));
                    }
                    if let Ok(mut read) = read.lock() {
                        read.append(&mut local);
                    }
                });
            }
        });
        let mut read = read.into_inner().unwrap_or_default();
        // File numbers in listing order, so each posting comes out sorted.
        read.sort_unstable_by_key(|(file, _, _)| *file);
        let mut index = Self::default();
        let mut lists: HashMap<u32, Vec<u32>> = HashMap::new();
        for (number, (file, stamp, found)) in read.into_iter().enumerate() {
            let Ok(number) = u32::try_from(number) else {
                break;
            };
            index.files.insert(files[file].to_owned(), number);
            index.stamps.push(stamp);
            for trigram in found {
                lists.entry(trigram).or_default().push(number);
            }
        }
        for (trigram, list) in lists {
            let start = index.bytes.len();
            let mut last = 0;
            for file in list {
                push_varint(&mut index.bytes, file - last);
                last = file;
            }
            let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(index.bytes.len()))
            else {
                break;
            };
            index.postings.insert(trigram, start..end);
        }
        index.bytes.shrink_to_fit();
        index
    }

    /// How many files it read.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.stamps.len()
    }

    /// The trigrams a search for `text` needs, or `None` when the index
    /// cannot narrow it.
    pub(crate) fn plan(text: &str, case_sensitive: bool, regex: bool) -> Option<Vec<u32>> {
        if regex || text.len() < 3 {
            return None;
        }
        // Ignoring case, a letter outside ASCII has other spellings the
        // index does not fold; such trigrams cannot be relied on.
        let usable: Vec<u32> = text
            .as_bytes()
            .windows(3)
            .filter(|window| case_sensitive || window.is_ascii())
            .map(trigram)
            .collect();
        (!usable.is_empty()).then_some(usable)
    }

    /// The files holding every one of `needed`.
    pub(crate) fn candidates(&self, needed: &[u32]) -> Candidates {
        let mut lists: Vec<Vec<u32>> = Vec::with_capacity(needed.len());
        for trigram in needed {
            match self.postings.get(trigram) {
                Some(range) => lists.push(decode(
                    &self.bytes[range.start as usize..range.end as usize],
                )),
                // A trigram no file holds: nothing indexed can match.
                None => return Candidates { bits: Vec::new() },
            }
        }
        lists.sort_by_key(Vec::len);
        let mut bits = vec![0u64; self.stamps.len().div_ceil(64)];
        if let Some((first, rest)) = lists.split_first() {
            for &file in first {
                if rest.iter().all(|list| list.binary_search(&file).is_ok()) {
                    bits[file as usize / 64] |= 1 << (file % 64);
                }
            }
        }
        Candidates { bits }
    }

    /// Whether the file at `path`, now `stamp`, can be passed over: the
    /// index read it as it is, and it is not among `candidates`.
    pub(crate) fn rules_out(&self, path: &str, stamp: Stamp, candidates: &Candidates) -> bool {
        self.files
            .get(path)
            .is_some_and(|&file| self.stamps[file as usize] == stamp && !candidates.holds(file))
    }
}
