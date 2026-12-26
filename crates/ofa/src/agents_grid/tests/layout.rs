use crate::agents_grid::layout::{
    GAP, MIN_TILE, Metrics, PAD, Step, columns, reveal, step, visible,
};

fn metrics() -> Metrics {
    Metrics::new(13., 13.)
}

#[test]
fn columns_follow_the_width_with_one_at_least() {
    assert_eq!(columns(0.), 1);
    assert_eq!(columns(200.), 1);
    let two = 2. * PAD + 2. * MIN_TILE + GAP;
    assert_eq!(columns(two - 1.), 1);
    assert_eq!(columns(two), 2);
    assert_eq!(columns(2. * PAD + 3. * MIN_TILE + 2. * GAP), 3);
}

#[test]
fn every_tile_is_as_tall_as_its_rows_need() {
    let m = metrics();
    assert!(m.tile() > 14. * m.row, "fourteen rows and the labels");
    assert!(
        Metrics::new(13., 20.).tile() > m.tile(),
        "a larger terminal face"
    );
}

#[test]
fn the_visible_range_covers_the_rows_on_screen_and_one_more() {
    let m = metrics();
    let pitch = m.tile() + GAP;
    // At the top, a viewport of one tile shows row 0 and overscans row 1.
    assert_eq!(visible(10, 2, m, 0., m.tile()), 0..4);
    // Scrolled to row 2: rows 1 to 3 (2 on screen, one each side).
    let top = PAD + m.header() + GAP + 2. * pitch;
    assert_eq!(visible(10, 2, m, top, m.tile() - 1.), 2..8);
    // The last row may be short.
    assert_eq!(visible(5, 2, m, top, 10. * pitch), 2..5);
    assert_eq!(visible(0, 2, m, 0., 500.), 0..0);
    assert_eq!(visible(5, 2, m, 0., 0.), 0..0);
}

#[test]
fn reveal_scrolls_only_when_the_tile_is_cut() {
    let m = metrics();
    let height = 2. * m.tile();
    assert_eq!(reveal(0, 1, m, 0., height), None);
    let below = reveal(4, 1, m, 0., height).unwrap();
    assert!(below > 0.);
    // Once scrolled there it is in view.
    assert_eq!(reveal(4, 1, m, below, height), None);
    let above = reveal(0, 1, m, below, height).unwrap();
    assert!(above < below);
}

#[test]
fn steps_move_by_tile_and_by_row_within_the_grid() {
    // Three columns, seven tiles: rows [0 1 2] [3 4 5] [6].
    let s = |from, to| step(from, 7, 3, to);
    assert_eq!(s(None, Step::Down), Some(0));
    assert_eq!(s(None, Step::End), Some(6));
    assert_eq!(s(Some(0), Step::Left), Some(0));
    assert_eq!(s(Some(0), Step::Right), Some(1));
    assert_eq!(s(Some(6), Step::Right), Some(6));
    assert_eq!(s(Some(1), Step::Down), Some(4));
    assert_eq!(s(Some(4), Step::Down), Some(4), "no tile below");
    assert_eq!(s(Some(4), Step::Up), Some(1));
    assert_eq!(s(Some(1), Step::Up), Some(1));
    assert_eq!(s(Some(5), Step::Home), Some(0));
    assert_eq!(s(Some(0), Step::End), Some(6));
    assert_eq!(step(None, 0, 3, Step::Down), None);
    assert_eq!(Step::of("enter"), None);
    assert_eq!(Step::of("home"), Some(Step::Home));
}
