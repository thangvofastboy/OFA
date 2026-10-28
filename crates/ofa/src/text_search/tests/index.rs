//! The trigram index narrows a search without changing what it finds.
use super::*;
use crate::text_search::index::{decode, push_varint};

fn plan(text: &str) -> Vec<u32> {
    TextIndex::plan(text, false, false).unwrap()
}

#[test]
fn postings_round_trip_through_their_coding() {
    let mut bytes = Vec::new();
    let mut last = 0;
    for file in [0u32, 1, 127, 128, 300, 70_000] {
        push_varint(&mut bytes, file - last);
        last = file;
    }
    assert_eq!(decode(&bytes), [0, 1, 127, 128, 300, 70_000]);
}

#[test]
fn a_query_reads_only_the_files_that_can_hold_it() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..50).map(|i| format!("f{i}.txt")).collect();
    for (i, name) in names.iter().enumerate() {
        let text = if i == 7 {
            "the Needle is here\n"
        } else {
            "nothing to see\n"
        };
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let index = TextIndex::build(dir.path(), &files, &AtomicBool::new(false));
    assert_eq!(index.len(), 50);
    let candidates = index.candidates(&plan("needle"));
    let regex = query("needle").compile().unwrap();
    let found = search(
        dir.path(),
        &files,
        &regex,
        Some((&index, &candidates)),
        &AtomicBool::new(false),
    );
    assert_eq!(found.hits.len(), 1);
    assert_eq!(found.hits[0].file, 7);
    assert_eq!(found.searched, 1, "one file read, not fifty");
    // A trigram no file holds rules every indexed file out.
    let none = index.candidates(&plan("zzzqqq"));
    let found = search(
        dir.path(),
        &files,
        &regex,
        Some((&index, &none)),
        &AtomicBool::new(false),
    );
    assert_eq!(found.searched, 0);
}

#[test]
fn a_file_changed_since_indexing_is_still_searched() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "old text\n").unwrap();
    let files = ["a.txt", "new.txt"];
    let index = TextIndex::build(dir.path(), &files, &AtomicBool::new(false));
    std::fs::write(dir.path().join("a.txt"), "now a needle in it\n").unwrap();
    std::fs::write(dir.path().join("new.txt"), "another needle\n").unwrap();
    let candidates = index.candidates(&plan("needle"));
    let regex = query("needle").compile().unwrap();
    let found = search(
        dir.path(),
        &files,
        &regex,
        Some((&index, &candidates)),
        &AtomicBool::new(false),
    );
    assert_eq!(
        found.hits.len(),
        2,
        "the changed file and the one never indexed"
    );
}

#[test]
fn queries_the_index_cannot_narrow_search_everything() {
    assert!(TextIndex::plan("ab", false, false).is_none(), "too short");
    assert!(TextIndex::plan(r"fn \w+", false, true).is_none(), "a regex");
    assert!(
        TextIndex::plan("Đức", false, false).is_none(),
        "no ASCII trigram"
    );
    assert!(
        TextIndex::plan("Đức", true, false).is_some(),
        "exact bytes are safe"
    );
    // Case folds into the index, so either case narrows the same way.
    assert_eq!(plan("NEEDLE"), plan("needle"));
}
