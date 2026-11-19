use super::*;
use std::sync::mpsc;

#[test]
fn a_finished_job_delivers_its_outcome_and_frees_the_slot() {
    static SLOT: Slot = Slot::new();
    let run = start(&SLOT, "test-finish", 0_u32, |_| 42_u32).unwrap();

    assert_eq!(outcome(&run).unwrap(), 42);
    assert!(
        !SLOT.is_taken(),
        "the slot is free once the outcome is seen"
    );
    thread_ended(&run);
    assert!(run.poll().is_none(), "the outcome is handed over once");
}

#[test]
fn a_panicking_job_is_stopped_and_frees_the_slot() {
    static SLOT: Slot = Slot::new();
    let run = start(&SLOT, "test-panic", (), |_| -> u32 { panic!("job failed") }).unwrap();

    assert!(matches!(outcome(&run), Err(Error::Stopped)));
    assert!(
        !SLOT.is_taken(),
        "the slot is free once the outcome is seen"
    );
    thread_ended(&run);
    assert!(run.poll().is_none(), "the outcome is handed over once");
    let again = start(&SLOT, "test-panic-again", (), |_| 1_u32).unwrap();
    assert_eq!(outcome(&again).unwrap(), 1);
}

#[test]
fn a_second_start_while_running_is_refused() {
    static SLOT: Slot = Slot::new();
    let (release, wait) = mpsc::channel::<()>();
    let first = start(&SLOT, "test-first", (), move |_| wait.recv().is_ok()).unwrap();

    let second = start(&SLOT, "test-second", (), |_| false);
    assert!(matches!(second, Err(Error::AlreadyRunning)));
    assert!(first.poll().is_none(), "the first run is unaffected");

    release.send(()).unwrap();
    assert!(outcome(&first).unwrap());
    assert!(
        !SLOT.is_taken(),
        "the slot is free once the outcome is seen"
    );
}

#[test]
fn cancel_is_observed_between_items() {
    static SLOT: Slot = Slot::new();
    let (started, wait_started) = mpsc::channel::<()>();
    let run = start(&SLOT, "test-cancel", 0_usize, move |job| {
        let mut items = 0_usize;
        while !job.cancelled() {
            items += 1;
            if items == 1 {
                started.send(()).unwrap();
            }
            std::thread::yield_now();
        }
        items
    })
    .unwrap();

    wait_started.recv().unwrap();
    run.cancel();
    assert!(outcome(&run).unwrap() >= 1);
}

#[test]
fn progress_written_by_the_job_is_visible() {
    static SLOT: Slot = Slot::new();
    let (written, wait_written) = mpsc::channel::<()>();
    let (release, wait) = mpsc::channel::<()>();
    let run = start(&SLOT, "test-progress", 0_u32, move |job| {
        *job.progress().lock().unwrap() = 3;
        written.send(()).unwrap();
        wait.recv().is_ok()
    })
    .unwrap();

    wait_written.recv().unwrap();
    assert_eq!(*run.progress().lock().unwrap(), 3);
    release.send(()).unwrap();
    assert!(outcome(&run).unwrap());
}
