use super::*;
use core::prelude::v1::test;

#[test]
fn a_partial_order_keeps_the_rest_in_their_default_places() {
    let order = Order::from_listed(&[Slot::ReportIssue, Slot::Theme, Slot::ReportIssue]);
    assert_eq!(
        order.0,
        [
            Slot::ReportIssue,
            Slot::Theme,
            Slot::KeepAwake,
            Slot::Shortcuts
        ]
    );
    assert_eq!(Order::from_listed(&[]), Order::default());
}

#[test]
fn moving_stops_at_either_end() {
    let order = Order::default();
    assert_eq!(order.moved(Slot::KeepAwake, true), order);
    let last = Slot::ALL[Slot::ALL.len() - 1];
    assert_eq!(order.moved(last, false), order);
    let moved = order.moved(Slot::Shortcuts, true);
    assert_eq!(moved.0[1], Slot::Shortcuts);
    assert_eq!(moved.0[2], Slot::Theme);
}

#[test]
fn unknown_names_are_refused() {
    #[derive(Deserialize)]
    struct File {
        order: Order,
    }
    let parsed: File = toml::from_str("order = [\"theme\"]").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(parsed.order.0[0], Slot::Theme);
    assert!(toml::from_str::<File>("order = [\"clock\"]").is_err());
}
