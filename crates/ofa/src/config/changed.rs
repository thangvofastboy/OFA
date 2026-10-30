//! The settings the GUI overrides file changes from their defaults, for
//! Settings › Configuration to list and take back one by one. Every key the
//! file sets is one, with its value as written; a table's keys are listed by
//! their dotted path. Taking one back removes it, and any table it empties,
//! so the default applies again.
use crate::Result;

/// Keys listed at most; a file with more is not one a person reads through.
const MAX: usize = 300;
/// A value longer than this is shortened for its row.
const MAX_VALUE: usize = 80;
/// Tables nested deeper than this are listed whole, by their own key.
const MAX_DEPTH: usize = 4;

/// One key the file sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Changed {
    /// The key and the tables above it, outermost first.
    pub(crate) path: Vec<String>,
    /// The value as the file writes it, shortened when long.
    pub(crate) value: String,
}

impl Changed {
    /// `colors.dark.accent` and the like.
    pub(crate) fn key(&self) -> String {
        self.path.join(".")
    }
}

/// Every key `text` sets, in file order; nothing when it does not parse,
/// since loading reports that on its own.
pub(crate) fn list(text: &str) -> Vec<Changed> {
    let Ok(document) = text.parse::<toml_edit::DocumentMut>() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    walk(document.as_table(), &mut Vec::new(), &mut out);
    out
}

fn walk(table: &dyn toml_edit::TableLike, path: &mut Vec<String>, out: &mut Vec<Changed>) {
    for (key, item) in table.iter() {
        if out.len() == MAX {
            return;
        }
        path.push(key.to_owned());
        match item.as_table_like().filter(|_| path.len() < MAX_DEPTH) {
            Some(inner) => walk(inner, path, out),
            None => {
                let value = item.to_string().trim().to_owned();
                if !value.is_empty() {
                    out.push(Changed {
                        path: path.clone(),
                        value: shorten(&value),
                    });
                }
            }
        }
        path.pop();
    }
}

fn shorten(value: &str) -> String {
    if value.chars().count() <= MAX_VALUE {
        return value.to_owned();
    }
    let mut short: String = value.chars().take(MAX_VALUE - 1).collect();
    short.push('…');
    short
}

/// Removes the key at `path` from `document`, then each table above it
/// that it leaves empty. A path the file does not have changes nothing.
pub(super) fn unset(document: &mut toml_edit::DocumentMut, path: &[String]) -> Result<()> {
    let Some((key, tables)) = path.split_last() else {
        return Ok(());
    };
    remove(document.as_table_mut(), tables, key);
    Ok(())
}

/// Removes `key` under `tables` from `table`; whether `table` is now empty.
fn remove(table: &mut dyn toml_edit::TableLike, tables: &[String], key: &str) -> bool {
    match tables.split_first() {
        None => {
            table.remove(key);
        }
        Some((first, rest)) => {
            let emptied = table
                .get_mut(first)
                .and_then(|item| item.as_table_like_mut())
                .is_some_and(|inner| remove(inner, rest, key));
            if emptied {
                table.remove(first);
            }
        }
    }
    table.is_empty()
}

#[cfg(test)]
mod tests;
