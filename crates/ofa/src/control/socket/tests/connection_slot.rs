use super::*;

#[test]
fn a_panicking_connection_frees_its_slot() {
    let open = Arc::new(AtomicUsize::new(0));
    let slot = ConnectionSlot::take(&open, 1).unwrap();
    assert!(ConnectionSlot::take(&open, 1).is_none());
    let panicked = thread::spawn(move || {
        let _slot = slot;
        panic!("connection failed");
    })
    .join();
    assert!(panicked.is_err());
    assert_eq!(open.load(Ordering::Acquire), 0);
    assert!(ConnectionSlot::take(&open, 1).is_some());
}
