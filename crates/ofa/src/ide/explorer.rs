//! The IDE mode's file tree: a checkout's files, as Git lists them, folded
//! into folders the user opens and closes. Pure, so the folding is tested
//! without a window; the panel only draws the rows it gives.
use crate::project_files::{Change, Listing};
use std::collections::{BTreeMap, HashSet};

/// One row the panel draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    /// Relative to the checkout, with `/` separators.
    pub(crate) path: String,
    /// The last part of `path`.
    pub(crate) name: String,
    pub(crate) depth: usize,
    pub(crate) kind: RowKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowKind {
    Folder {
        open: bool,
        /// Whether a file inside it has a change Git reports.
        changed: bool,
    },
    File(Option<Change>),
}

/// A folder's contents: folders first, then files, each sorted by name.
#[derive(Debug, Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    files: BTreeMap<String, Option<Change>>,
    changed: bool,
}

/// The tree of one checkout, and which of its folders are open.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    root: Folder,
    /// The folders the user flipped from how they start: closed, or open
    /// when only changes show.
    flipped: HashSet<String>,
    /// Only the files Git reports a change in, every folder open at first,
    /// as a review lists them.
    pub(crate) changed_only: bool,
    /// The rows to draw, worked out again only when a folder opens or
    /// closes, never per frame.
    rows: Vec<Row>,
    /// Whether Git listed more files than the tree holds.
    pub(crate) truncated: bool,
    pub(crate) count: usize,
}

impl Tree {
    /// The tree of `listing`, keeping the folders `flipped` that still
    /// exist; `changed_only` leaves out the files without a change.
    pub(crate) fn new(listing: &Listing, flipped: HashSet<String>, changed_only: bool) -> Self {
        let mut root = Folder::default();
        let mut count = 0;
        for entry in &listing.files {
            if changed_only && entry.change.is_none() {
                continue;
            }
            count += 1;
            let mut folder = &mut root;
            let mut parts = entry.path.split('/').peekable();
            while let Some(part) = parts.next() {
                if part.is_empty() {
                    continue;
                }
                if entry.change.is_some() {
                    folder.changed = true;
                }
                if parts.peek().is_none() {
                    folder.files.insert(part.to_owned(), entry.change);
                } else {
                    folder = folder.folders.entry(part.to_owned()).or_default();
                }
            }
        }
        let mut tree = Self {
            root,
            flipped,
            changed_only,
            rows: Vec::new(),
            truncated: listing.truncated,
            count,
        };
        tree.layout();
        tree
    }

    /// The folders flipped now, to keep across a fresh listing.
    pub(crate) fn flipped_folders(&self) -> HashSet<String> {
        self.flipped.clone()
    }

    fn is_open(&self, path: &str) -> bool {
        self.flipped.contains(path) != self.changed_only
    }

    /// Opens a closed folder or closes an open one.
    pub(crate) fn toggle(&mut self, path: &str) {
        if !self.flipped.remove(path) {
            self.flipped.insert(path.to_owned());
        }
        self.layout();
    }

    /// Opens every folder above `path`, so the file shows.
    pub(crate) fn reveal(&mut self, path: &str) {
        let mut end = 0;
        while let Some(slash) = path[end..].find('/') {
            end += slash;
            let folder = &path[..end];
            match self.changed_only {
                true => self.flipped.remove(folder),
                false => self.flipped.insert(folder.to_owned()),
            };
            end += 1;
        }
        self.layout();
    }

    /// The rows to draw, top to bottom: each open folder's contents follow
    /// it, one level deeper.
    pub(crate) fn rows(&self) -> &[Row] {
        &self.rows
    }

    fn layout(&mut self) {
        let mut rows = Vec::new();
        self.push(&self.root, "", 0, &mut rows);
        self.rows = rows;
    }

    fn push(&self, folder: &Folder, prefix: &str, depth: usize, rows: &mut Vec<Row>) {
        let path = |name: &str| {
            if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            }
        };
        for (name, inner) in &folder.folders {
            let path = path(name);
            let open = self.is_open(&path);
            rows.push(Row {
                path: path.clone(),
                name: name.clone(),
                depth,
                kind: RowKind::Folder {
                    open,
                    changed: inner.changed,
                },
            });
            if open {
                self.push(inner, &path, depth + 1, rows);
            }
        }
        for (name, change) in &folder.files {
            rows.push(Row {
                path: path(name),
                name: name.clone(),
                depth,
                kind: RowKind::File(*change),
            });
        }
    }
}

#[cfg(test)]
mod tests;
