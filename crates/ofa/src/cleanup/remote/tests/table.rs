//! The remote table is the local dev tool caches that start ticked,
//! declared once in `HOME_GROUPS`, and every value it puts in a script is
//! a fixed, plain word.
use super::*;
use crate::cleanup::{
    ItemKind,
    home::{HOME_GROUPS, Marker, Running},
};

#[test]
fn the_rows_are_exactly_the_ticked_dev_tool_caches() {
    let expected: Vec<&str> = HOME_GROUPS[0]
        .iter()
        .filter(|source| source.ticked && source.kind == ItemKind::DevCache)
        .map(|source| source.name)
        .collect();
    let names: Vec<&str> = table_mod::rows().iter().map(|row| row.name).collect();
    assert_eq!(names, expected);
    assert!(!names.is_empty());
}

fn plain(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

#[test]
fn every_suffix_is_a_fixed_relative_ascii_path() {
    for row in table_mod::rows() {
        if row.suffix.is_empty() {
            continue;
        }
        assert!(
            row.suffix
                .split('/')
                .all(|part| plain(part) && part != ".."),
            "{}: {}",
            row.name,
            row.suffix
        );
    }
}

#[test]
fn markers_and_programs_are_plain_words() {
    for row in table_mod::rows() {
        if let Marker::All(names) | Marker::Any(names) = row.marker {
            assert!(names.iter().all(|name| plain(name)), "{}", row.name);
        }
        for running in row.running {
            let (Running::Contains(word) | Running::Program(word)) = running;
            assert!(plain(word), "{}: {word}", row.name);
        }
    }
}

#[test]
fn the_script_holds_every_row_and_no_one_s_path() {
    let body = script_mod::scan_body(&table_mod::rows(), script_mod::HEARTBEAT_SECS);
    for (index, row) in table_mod::rows().iter().enumerate() {
        assert!(body.contains(&format!("scan_row {index} ")), "{}", row.name);
    }
    assert!(!body.contains("/home/"));
}
