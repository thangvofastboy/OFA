//! The groups in the user's own folders: dev tool, app, IDE and agent
//! caches, Trash, and old temp files. None of them finds anything yet, so
//! the report holds no entry of theirs and the drawer shows no row.

/// One thing a home group offers. No group makes one yet, so no value of
/// it exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {}

/// What the home groups found.
#[derive(Debug, Default)]
pub(crate) struct Home {
    pub(crate) found: Vec<Entry>,
}

/// Scan the home groups; for now they find nothing.
pub(super) fn scan() -> Home {
    Home::default()
}
