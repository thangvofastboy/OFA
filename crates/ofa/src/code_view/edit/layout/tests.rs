use super::*;

#[test]
fn long_lines_wrap_after_a_space_that_fits() {
    assert_eq!(wrap("short", 20), std::slice::from_ref(&(0..5)));
    assert_eq!(wrap("one two three four", 9), [0..8, 8..14, 14..18]);
    let solid = "x".repeat(20);
    assert_eq!(wrap(&solid, 8), [0..8, 8..16, 16..20]);
}

#[test]
fn rows_leave_out_folded_lines_and_split_wrapped_ones() {
    let text = format!("fn a() {{\n    {}\n}}\nend", "word ".repeat(10));
    let buffer = Buffer::new(&text);
    let mut folds = Folds::default();
    let mut layout = Layout::default();
    layout.update(&buffer, &folds, None);
    assert_eq!(layout.len(), 4);

    layout.update(&buffer, &folds, Some(20));
    assert!(layout.len() > 4, "line 1 wraps");
    let wrapped = layout.first_row(2) - layout.first_row(1);
    assert!(wrapped >= 2);
    assert_eq!(layout.row_of(1, 0), layout.first_row(1));

    assert!(folds.toggle(&buffer, 0));
    layout.update(&buffer, &folds, None);
    assert_eq!(layout.len(), 3, "the block's inside is one row");
    assert_eq!(layout.first_row(1), 0, "a hidden line finds its fold");
    assert_eq!(layout.row(1).map(|row| row.line), Some(2));
}
