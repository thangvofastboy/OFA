use super::*;

/// A worker gone between requests took its guard with it, so the cup it
/// left full empties on the next click instead of staying full.
#[gpui::test]
fn a_gone_worker_leaves_the_cup_empty(cx: &mut gpui::TestAppContext) {
    let reports = Reports::default();
    cx.update(|cx| {
        let (worker, requests) = std::sync::mpsc::sync_channel(1);
        drop(requests);
        cx.set_global(Caffeine {
            cup: Cup::On(Mode::Indefinite),
            worker: Some(worker),
            ..Caffeine::default()
        });
        toggle(cx, reports.sink());
    });
    cx.run_until_parked();
    assert_eq!(cup_of(cx), Cup::Off);
    let errors = reports.take();
    assert!(
        matches!(
            errors.as_slice(),
            [Error::Caffeine(CaffeineError::WorkerStopped)]
        ),
        "{errors:?}"
    );
}
