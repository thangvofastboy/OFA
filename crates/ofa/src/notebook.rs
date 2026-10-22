//! The notebook: notes, prompts for an AI, and tasks the user keeps, one
//! Markdown file each in a folder beside the app's config. Plain files, so
//! any editor opens them and any sync tool carries them to another machine;
//! the app, the command line and the page read and write the same folder.
//!
//! A file starts with a small header between `---` lines (kind, title,
//! pinned, done, updated) and holds the note's text after it. Nothing here
//! runs a note: a prompt is only text until the user sends it.
mod error;
pub(crate) mod scratchpad;
mod store;

#[cfg(test)]
mod tests;

pub use error::Error;
pub(crate) use store::{Kind, Library, Note};

/// Notes read from a folder at most; more files are left unread.
pub(crate) const MAX_NOTES: usize = 2_000;
/// Characters in a title.
pub(crate) const MAX_TITLE: usize = 120;
/// Bytes in a note's text.
pub(crate) const MAX_BODY: usize = 64 * 1024;
