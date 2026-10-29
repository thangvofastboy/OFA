use super::*;
use core::prelude::v1::test;

#[test]
fn bars_are_as_long_as_their_share_of_the_largest() {
    let drawn = bars(
        [
            ("ada".to_owned(), 4.),
            ("bob".to_owned(), 1.),
            ("cy".to_owned(), 0.),
        ],
        |usd| format!("${usd:.2}"),
    );
    let shares: Vec<f32> = drawn.iter().map(|bar| bar.share).collect();
    assert_eq!(shares, [1., 0.25, 0.]);
    assert_eq!(drawn[1].value, "$1.00");
    assert_eq!(drawn[0].label, "ada");
}

#[test]
fn nothing_to_compare_draws_no_bar() {
    let drawn = bars([("ada".to_owned(), 0.)], |count| format!("{count:.0}"));
    assert_eq!(drawn[0].share, 0.);
    assert!(bars(Vec::new(), |count| format!("{count}")).is_empty());
}
