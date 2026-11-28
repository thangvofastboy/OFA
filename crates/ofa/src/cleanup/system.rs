//! The groups only the administrator can clean: the apt cache, unused
//! packages and old kernels, old snap revisions, and the system journal.
//! None of them finds anything yet, so the report holds no entry of theirs
//! and the drawer shows no row.

/// One thing a system group offers. No group makes one yet, so no value
/// of it exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {}

/// What the system groups found.
#[derive(Debug, Default)]
pub(crate) struct System {
    pub(crate) found: Vec<Entry>,
}

/// Scan the system groups; for now they find nothing.
pub(super) fn scan() -> System {
    System::default()
}
