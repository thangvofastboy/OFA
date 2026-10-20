use super::*;

fn entries(labels: &[&str]) -> Vec<Entry> {
    labels
        .iter()
        .map(|label| {
            Entry::new(
                (*label).to_owned(),
                String::new(),
                "",
                Action::Native(Command::Settings),
                None,
            )
        })
        .collect()
}

fn ranked(labels: &[&str], query: &str) -> Vec<search::Hit> {
    let entries = entries(labels);
    let mut matcher = search::matcher();
    search::rank(
        &entries,
        0..entries.len(),
        &search::Query::parse(query),
        &mut matcher,
    )
}

#[test]
fn a_query_without_marks_finds_the_word_with_them() {
    let labels = ["Open Logs", "Tiếng Việt", "Cài đặt", "Đăng nhập"];
    for (query, expected) in [
        ("tieng viet", 1),
        ("cai dat", 2),
        ("dang nhap", 3),
        ("DANG", 3),
        ("đăng", 3),
        ("cài đặt", 2),
    ] {
        let hits = ranked(&labels, query);
        assert_eq!(hits.first().map(|hit| hit.index), Some(expected), "{query}");
    }
}

#[test]
fn a_query_that_matches_nothing_still_matches_nothing() {
    assert!(ranked(&["Tiếng Việt", "Cài đặt"], "zzzz").is_empty());
}

#[test]
fn highlights_for_a_folded_match_land_on_whole_characters() {
    let label = "Cài đặt";
    let hits = ranked(&[label], "dat");
    let ranges = &hits[0].highlights.label;
    assert!(!ranges.is_empty());
    for range in ranges {
        assert!(label.is_char_boundary(range.start) && label.is_char_boundary(range.end));
    }
    let shown: String = ranges.iter().map(|range| &label[range.clone()]).collect();
    assert_eq!(shown, "đặt");
}
