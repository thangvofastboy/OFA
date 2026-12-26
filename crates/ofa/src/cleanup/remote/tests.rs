#![allow(clippy::unwrap_used)]
use super::*;
// The test files below share these modules' names.
use super::{
    Item as RemoteItem, parse as parse_mod, scan as scan_mod, script as script_mod,
    table as table_mod,
};

mod parse;
mod scan;
#[cfg(target_os = "linux")]
mod script;
mod table;

/// One output record: each field NUL-terminated, as the scripts print it.
fn record(fields: &[&str]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for field in fields {
        bytes.extend_from_slice(field.as_bytes());
        bytes.push(0);
    }
    bytes
}

/// Records joined in order.
fn records(all: &[&[&str]]) -> Vec<u8> {
    all.iter().flat_map(|fields| record(fields)).collect()
}

/// The row the table names `name`, and its number.
fn row(name: &str) -> (usize, table_mod::Row) {
    table_mod::rows()
        .into_iter()
        .enumerate()
        .find(|(_, row)| row.name == name)
        .unwrap()
}
