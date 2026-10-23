use super::{PAGE_SIZE, page_count, window};

#[test]
fn an_empty_or_short_list_is_one_page() {
    assert_eq!(page_count(0), 1);
    assert_eq!(page_count(1), 1);
    assert_eq!(page_count(PAGE_SIZE), 1);
    assert_eq!(page_count(PAGE_SIZE + 1), 2);
}

#[test]
fn each_page_is_its_own_window_and_the_last_is_short() {
    let total = PAGE_SIZE * 2 + 5;
    assert_eq!(window(total, 0), 0..PAGE_SIZE);
    assert_eq!(window(total, 1), PAGE_SIZE..PAGE_SIZE * 2);
    assert_eq!(window(total, 2), PAGE_SIZE * 2..total);
}

#[test]
fn a_page_past_the_end_is_empty_and_never_out_of_range() {
    assert_eq!(window(10, 5), 10..10);
    assert_eq!(window(0, 0), 0..0);
    for total in [0, 1, PAGE_SIZE, PAGE_SIZE + 1, 3 * PAGE_SIZE] {
        for page in 0..page_count(total) {
            let span = window(total, page);
            assert!(span.end <= total && span.start <= span.end);
        }
    }
}

#[test]
fn every_row_is_on_exactly_one_page() {
    let total = PAGE_SIZE * 3 + 7;
    let covered: usize = (0..page_count(total))
        .map(|page| window(total, page).len())
        .sum();
    assert_eq!(covered, total);
}
