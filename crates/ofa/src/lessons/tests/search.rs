use super::*;

#[test]
fn search_ignores_case_and_keeps_the_numbers_list_shows() {
    let mut lessons = Lessons::default();
    lessons.add("run cargo fmt first", Kind::Fact).unwrap();
    lessons.add("Tests need jq", Kind::Fact).unwrap();
    lessons.add("tests need jq", Kind::Fact).unwrap();
    let found = lessons.search("CARGO");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1.text, "run cargo fmt first");
    let jq = lessons.search("jq");
    assert_eq!(jq.len(), 1);
    assert_eq!(jq[0].0, 1, "the confident lesson sorts first");
    assert!(lessons.search("nothing").is_empty());
}
