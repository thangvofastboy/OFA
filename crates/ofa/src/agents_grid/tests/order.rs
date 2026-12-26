use super::key;
use crate::agents_grid::order::Order;

#[test]
fn merging_keeps_the_order_appends_new_tiles_and_drops_gone_ones() {
    let mut order = Order::default();
    assert!(order.rebuild(&[key("a", "p1"), key("a", "p2"), key("b", "p1")]));
    // The sidebar now lists them another way, without a:p2, with b:p9 first.
    let listed = [key("b", "p9"), key("b", "p1"), key("a", "p1")];
    assert!(order.merge(&listed));
    assert_eq!(
        order.keys(),
        [key("a", "p1"), key("b", "p1"), key("b", "p9")]
    );
    assert!(!order.merge(&listed), "nothing new");
    assert_eq!(order.position(&key("b", "p9")), Some(2));
    assert_eq!(order.position(&key("a", "p2")), None);
}

#[test]
fn rebuilding_takes_the_sidebars_order() {
    let mut order = Order::default();
    order.rebuild(&[key("a", "p1"), key("a", "p2")]);
    assert!(order.rebuild(&[key("a", "p2"), key("a", "p1")]));
    assert_eq!(order.keys(), [key("a", "p2"), key("a", "p1")]);
    assert!(!order.rebuild(&[key("a", "p2"), key("a", "p1")]));
}

#[test]
fn the_same_pane_on_two_hosts_is_two_tiles() {
    let mut order = Order::default();
    order.merge(&[key("a", "p1"), key("b", "p1")]);
    assert_eq!(order.keys().len(), 2);
}
