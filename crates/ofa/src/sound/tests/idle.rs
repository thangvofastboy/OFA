//! The worker sleeps until it has something to do, rather than waking on a
//! timer, yet still loads its settings, reloads them, and ends promptly.
use super::*;

/// A worker whose every settings load is reported on `loads`.
fn counting() -> (Service, mpsc::Receiver<()>) {
    let (loaded, loads) = mpsc::sync_channel(8);
    let service = Service::start(
        move || {
            let _ = loaded.try_send(());
            Ok(Settings::default())
        },
        |_, _, _, _, _| Ok(()),
    );
    (service, loads)
}

#[test]
fn the_worker_loads_its_settings_before_any_sound_is_asked_for() {
    let (service, loads) = counting();
    loads.recv_timeout(Duration::from_secs(3)).unwrap();
    // The worker publishes what it loaded just after the load returns.
    let deadline = Instant::now() + Duration::from_secs(3);
    while service.settings.lock().unwrap().is_none() {
        assert!(
            Instant::now() < deadline,
            "the settings were never published"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_reload_wakes_an_idle_worker_without_a_job() {
    let (service, loads) = counting();
    loads.recv_timeout(Duration::from_secs(3)).unwrap();
    // Idle: nothing reloads on its own.
    assert!(loads.recv_timeout(Duration::from_millis(200)).is_err());
    service.reload();
    loads.recv_timeout(Duration::from_secs(3)).unwrap();
}

#[test]
fn dropping_the_service_ends_an_idle_worker() {
    let (service, loads) = counting();
    loads.recv_timeout(Duration::from_secs(3)).unwrap();
    drop(service);
    // The worker owns the loader, so its end disconnects `loads`.
    assert!(matches!(
        loads.recv_timeout(Duration::from_secs(3)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}
