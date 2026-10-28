use super::*;

const TEXT: &str = "fn a() {\n    one();\n\n    two();\n}\nfn b() {}\n";

#[test]
fn blocks_follow_indentation_past_blank_lines() {
    let buffer = Buffer::new(TEXT);
    assert_eq!(block_end(&buffer, 0), Some(3));
    assert_eq!(block_end(&buffer, 1), None);
    assert_eq!(block_end(&buffer, 5), None);
}

#[test]
fn folding_hides_a_block_until_the_caret_needs_it() {
    let buffer = Buffer::new(TEXT);
    let mut folds = Folds::default();
    assert!(folds.toggle(&buffer, 0));
    assert!(!folds.toggle(&buffer, 1), "line 1 starts no block");
    assert_eq!(folds.hidden(&buffer).get(&0), Some(&3));
    assert!(folds.hides(&buffer, 2));
    assert!(!folds.hides(&buffer, 4));
    assert!(folds.unfold_around(&buffer, 2));
    assert!(!folds.is_folded(0));
    folds.fold_around(&buffer, 3);
    assert!(folds.is_folded(0));
    assert!(folds.toggle_if_folded(0));
}

/// The quick answers the gutter and breadcrumbs use agree with walking each
/// block to its end.
#[test]
fn quick_block_answers_match_walking_the_blocks() {
    let text = "mod m {\n    fn a() {\n        one();\n\n        if x {\n            two();\n        }\n    }\n\n    fn b() {}\n}\n\nfn c() {\n\tthree();\n}\n";
    let buffer = Buffer::new(text);
    let count = buffer.line_count();
    for line in 0..count {
        assert_eq!(
            starts_block(&buffer, line),
            block_end(&buffer, line).is_some(),
            "line {line}"
        );
        let mut walked: Vec<usize> = (0..line)
            .filter(|&start| block_end(&buffer, start).is_some_and(|end| end >= line))
            .collect();
        walked.reverse();
        assert_eq!(holding(&buffer, line), walked, "line {line}");
    }
}
