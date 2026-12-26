//! What the device prints is untrusted: a record is taken only whole, in
//! order, with each field checked, and anything else fails the whole scan.
use super::*;
use crate::cleanup::fixtures::FileId;
use parse_mod::{Error as ParseError, Parser, Why};
use std::io::Write;

const LIMIT: usize = 64 * 1024;

fn parse(bytes: &[u8]) -> Result<parse_mod::Parsed, ParseError> {
    let rows = table_mod::rows();
    let mut parser = Parser::new(&rows, LIMIT);
    // A refused write is the parser stopping the script; `finish` says why.
    let _ = parser.write_all(bytes);
    parser.finish()
}

fn cargo_cache() -> (String, String) {
    let (index, row) = row("cargo registry cache");
    (index.to_string(), format!("/home/u/.cargo/{}", row.suffix))
}

fn found(path: &str) -> Vec<u8> {
    let (n, _) = cargo_cache();
    records(&[
        &["U", "Linux"],
        &["F", "1000"],
        &["S", &n],
        &["H"],
        &["R", &n, path, "2049", "77", "4096", "0"],
    ])
}

#[test]
fn a_whole_scan_reads_its_rows_refusals_and_free_space() {
    let (n, path) = cargo_cache();
    let (pip, _) = row("pip");
    let bytes = records(&[
        &["U", "Linux"],
        &["H"],
        &["F", "1000"],
        &["S", &n],
        &["H"],
        &["H"],
        &["R", &n, &path, "2049", "77", "4096", "1"],
        &["S", &pip.to_string()],
        &["E", &pip.to_string(), "marker"],
    ]);
    let parsed = parse(&bytes).unwrap();
    assert_eq!(parsed.uname, "Linux");
    assert_eq!(parsed.free_kib, Some(1000));
    assert_eq!(
        parsed.items,
        vec![RemoteItem::DevCache {
            busy: true,
            file: FileId { dev: 2049, ino: 77 },
            kib: 4096,
            path,
            row: "cargo registry cache",
        }]
    );
    assert_eq!(parsed.refused, vec![("pip", Why::Marker)]);
}

#[test]
fn a_name_with_a_newline_a_tab_or_a_control_byte_is_refused() {
    for bad in [
        "/home/u/.cargo/re\ngistry/cache",
        "/home/u/.cargo/\tx/registry/cache",
        "/home/u/\u{1b}[2J/.cargo/registry/cache",
    ] {
        assert!(
            matches!(parse(&found(bad)), Err(ParseError::ControlByte)),
            "{bad:?}"
        );
    }
}

#[test]
fn bytes_that_are_not_utf_8_are_refused_not_converted() {
    let (n, _) = cargo_cache();
    let mut bytes = records(&[&["U", "Linux"], &["S", &n], &["R", &n]]);
    bytes.extend_from_slice(b"/home/u/\xff/.cargo/registry/cache\0");
    bytes.extend(records(&[&["2049", "77", "4096", "0"]]));
    assert!(matches!(parse(&bytes), Err(ParseError::NotUtf8)));
}

#[test]
fn a_path_that_is_relative_or_starts_with_a_dash_is_refused() {
    for bad in [
        "-rf/registry/cache",
        "home/u/.cargo/registry/cache",
        "./registry/cache",
    ] {
        assert!(
            matches!(parse(&found(bad)), Err(ParseError::RelativePath)),
            "{bad}"
        );
    }
}

#[test]
fn a_path_that_does_not_end_in_its_row_s_folder_is_refused() {
    for bad in [
        "/home/u",
        "/",
        "/home/u/.cargo/registry/cache/..",
        "/etc/registry/cache2",
    ] {
        assert!(parse(&found(bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_forged_extra_record_is_refused() {
    let (n, path) = cargo_cache();
    let row = ["R", n.as_str(), path.as_str(), "2049", "77", "4096", "0"];
    // A second result for the same row, without a start.
    let mut bytes = found(&path);
    bytes.extend(record(&row));
    assert!(matches!(parse(&bytes), Err(ParseError::Unexpected('R'))));
    // A second uname.
    let mut bytes = found(&path);
    bytes.extend(record(&["U", "Linux"]));
    assert!(matches!(parse(&bytes), Err(ParseError::Unexpected('U'))));
    // A row started twice, or out of order.
    let bytes = records(&[&["U", "Linux"], &["S", &n], &row, &["S", &n]]);
    assert!(matches!(parse(&bytes), Err(ParseError::Unexpected('S'))));
}

#[test]
fn a_wrong_field_count_is_refused() {
    let (n, path) = cargo_cache();
    // One field short: the next record's tag is read as its last field.
    let bytes = records(&[
        &["U", "Linux"],
        &["S", &n],
        &["R", &n, &path, "2049", "77", "4096"],
        &["S", "1"],
    ]);
    assert!(parse(&bytes).is_err());
    // Cut in the middle of a record.
    let bytes = records(&[&["U", "Linux"], &["S", &n], &["R", &n, &path]]);
    assert!(matches!(parse(&bytes), Err(ParseError::Incomplete)));
    // Cut in the middle of a field.
    let mut bytes = records(&[&["U", "Linux"]]);
    bytes.extend_from_slice(b"F\x00100");
    assert!(matches!(parse(&bytes), Err(ParseError::Incomplete)));
}

#[test]
fn an_unknown_tag_or_reason_is_refused() {
    let bytes = records(&[&["U", "Linux"], &["X", "1"]]);
    assert!(matches!(parse(&bytes), Err(ParseError::UnknownTag)));
    let (n, _) = cargo_cache();
    let bytes = records(&[&["U", "Linux"], &["S", &n], &["E", &n, "whatever"]]);
    assert!(matches!(parse(&bytes), Err(ParseError::UnknownReason)));
}

#[test]
fn a_row_the_table_does_not_have_is_refused() {
    let past = table_mod::rows().len().to_string();
    let bytes = records(&[&["U", "Linux"], &["S", &past]]);
    assert!(matches!(parse(&bytes), Err(ParseError::UnknownRow)));
}

#[test]
fn numbers_are_plain_decimal_and_flags_are_zero_or_one() {
    let (n, path) = cargo_cache();
    for (dev, ino, kib, busy) in [
        ("-1", "77", "4096", "0"),
        ("2049", "0x4d", "4096", "0"),
        ("2049", "77", "99999999999999999999999", "0"),
        ("2049", "77", "", "0"),
        ("2049", "77", "4096", "yes"),
    ] {
        let bytes = records(&[
            &["U", "Linux"],
            &["S", &n],
            &["R", &n, &path, dev, ino, kib, busy],
        ]);
        assert!(parse(&bytes).is_err(), "{dev} {ino} {kib} {busy}");
    }
}

#[test]
fn output_past_the_limit_is_refused() {
    let rows = table_mod::rows();
    let mut parser = Parser::new(&rows, 64);
    let mut bytes = records(&[&["U", "Linux"]]);
    bytes.extend(std::iter::repeat_n(b"H\0".to_vec(), 64).flatten());
    assert!(parser.write_all(&bytes).is_err());
    assert!(matches!(parser.finish(), Err(ParseError::TooLarge)));
}

#[test]
fn a_field_longer_than_a_path_may_be_is_refused() {
    let long = format!("/{}/registry/cache", "a".repeat(5000));
    assert!(matches!(
        parse(&found(&long)),
        Err(ParseError::FieldTooLong)
    ));
}

#[test]
fn the_first_record_must_say_the_system() {
    let bytes = records(&[&["F", "1000"]]);
    assert!(matches!(parse(&bytes), Err(ParseError::Unexpected('F'))));
    assert!(matches!(parse(&[]), Err(ParseError::MissingUname)));
}

#[test]
fn a_row_left_open_at_the_end_is_incomplete() {
    let (n, _) = cargo_cache();
    let bytes = records(&[&["U", "Linux"], &["S", &n], &["H"]]);
    assert!(matches!(parse(&bytes), Err(ParseError::Incomplete)));
}

#[test]
fn a_name_with_a_bidi_control_or_another_format_character_is_refused() {
    for bad in [
        "/home/u/\u{202e}gpj/.cargo/registry/cache",
        "/home/u/x\u{200b}/.cargo/registry/cache",
        "/home/u/\u{2066}x\u{2069}/.cargo/registry/cache",
        "/home/u/\u{feff}x/.cargo/registry/cache",
        "/home/u/\u{ad}x/.cargo/registry/cache",
        "/home/u/x\u{2028}/.cargo/registry/cache",
        "/home/u/x\u{e0041}/.cargo/registry/cache",
    ] {
        assert!(
            matches!(parse(&found(bad)), Err(ParseError::ControlByte)),
            "{bad:?}"
        );
    }
    // Plain non-ASCII names are fine.
    assert!(parse(&found("/home/ü/.cargo/registry/cache")).is_ok());
}

#[test]
fn a_ps_that_cannot_list_processes_is_said_once_before_the_rows() {
    let (n, path) = cargo_cache();
    let warned = records(&[
        &["U", "Linux"],
        &["W", "ps"],
        &["S", &n],
        &["R", &n, &path, "1", "2", "3", "1"],
    ]);
    let parsed = parse(&warned).unwrap();
    assert!(parsed.ps_unsupported);
    assert!(!parse(&found(&path)).unwrap().ps_unsupported);
    let twice = records(&[&["U", "Linux"], &["W", "ps"], &["W", "ps"]]);
    assert!(matches!(parse(&twice), Err(ParseError::Unexpected('W'))));
    let late = records(&[
        &["U", "Linux"],
        &["S", &n],
        &["R", &n, &path, "1", "2", "3", "1"],
        &["W", "ps"],
    ]);
    assert!(matches!(parse(&late), Err(ParseError::Unexpected('W'))));
    let unknown = records(&[&["U", "Linux"], &["W", "docker"]]);
    assert!(matches!(parse(&unknown), Err(ParseError::UnknownWarning)));
    let first = records(&[&["W", "ps"], &["U", "Linux"]]);
    assert!(matches!(parse(&first), Err(ParseError::Unexpected('W'))));
}
