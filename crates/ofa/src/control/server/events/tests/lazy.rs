use super::*;

#[gpui::test]
fn nothing_is_compared_before_the_first_events_call(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        record(cx);
        assert!(!cx.has_global::<Log>(), "a tick started the log");
        begin(cx);
        let log = cx.global::<Log>();
        assert!(log.seen.is_some(), "the first call takes the baseline");
        assert_eq!(log.seq, 0, "the baseline is not a burst of events");
        // Later calls keep the log they find.
        begin(cx);
        record(cx);
        assert_eq!(cx.global::<Log>().seq, 0);
    });
}
