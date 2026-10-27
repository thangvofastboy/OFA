use super::*;

#[test]
fn tabs_draw_to_the_next_stop_and_map_both_ways() {
    let shown = Shown::new("a\tb\t\tc");
    assert_eq!(shown.text, "a   b       c");
    assert_eq!(shown.drawn(1), 1);
    assert_eq!(shown.drawn(2), 4);
    assert_eq!(shown.drawn(5), 12);
    // Inside a tab's spaces, the nearer edge.
    assert_eq!(shown.source(2), 1);
    assert_eq!(shown.source(3), 2);
    assert_eq!(shown.source(12), 5);
    assert_eq!(shown.source(99), 6);
}

#[test]
fn unsafe_characters_draw_as_dots_and_keep_their_place() {
    let line = "a\u{202e}b\u{1b}c";
    let shown = Shown::new(line);
    assert_eq!(shown.text, "a\u{b7}b\u{b7}c");
    let b = line.find('b').unwrap_or_default();
    assert_eq!(shown.drawn(b), 3);
    assert_eq!(shown.source(3), b);
    assert_eq!(shown.drawn_range(0..line.len()), 0..shown.text.len());
}

#[test]
fn multibyte_text_maps_at_character_boundaries() {
    let line = "Ti\u{1ebf}ng Vi\u{1ec7}t";
    let shown = Shown::new(line);
    assert_eq!(shown.text, line);
    for (index, _) in line.char_indices() {
        assert_eq!(shown.drawn(index), index);
        assert_eq!(shown.source(index), index);
    }
}
