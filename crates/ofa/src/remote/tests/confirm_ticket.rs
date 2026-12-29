//! Remote confirm tickets: single use, bound to their device and command,
//! and short-lived by both clocks.
use crate::remote::{
    confirm_ticket::{LIFETIME_SECONDS, MAX_PER_DEVICE, Spent, Tickets},
    confirmed::Confirmed,
};
use std::time::{Duration, Instant};

const UNIX: i64 = 1_700_000_000;

fn issue(tickets: &Tickets, device: &str, now: Instant) -> String {
    tickets
        .issue(device, "Quit".to_owned(), Confirmed::Quit, 0, now, UNIX)
        .unwrap()
}

#[test]
fn a_ticket_runs_once_for_its_device_and_command() {
    let tickets = Tickets::default();
    let now = Instant::now();
    let id = issue(&tickets, "phone", now);
    assert_eq!(id.len(), 32);
    assert_eq!(
        tickets.redeem("laptop", &id, "Quit", 0, now, UNIX),
        Err(Spent::Unknown)
    );
    assert_eq!(
        tickets.redeem("phone", &id, "Quit", 0, now, UNIX),
        Ok(Confirmed::Quit)
    );
    assert_eq!(
        tickets.redeem("phone", &id, "Quit", 0, now, UNIX),
        Err(Spent::Unknown)
    );
}

#[test]
fn another_command_spends_the_ticket_without_running() {
    let tickets = Tickets::default();
    let now = Instant::now();
    let id = issue(&tickets, "phone", now);
    assert_eq!(
        tickets.redeem("phone", &id, "Window(Detach)", 0, now, UNIX),
        Err(Spent::OtherCommand)
    );
    assert_eq!(
        tickets.redeem("phone", &id, "Quit", 0, now, UNIX),
        Err(Spent::Unknown)
    );
}

#[test]
fn a_ticket_expires_by_either_clock() {
    let tickets = Tickets::default();
    let now = Instant::now();
    let late = now + Duration::from_secs(u64::from(LIFETIME_SECONDS));
    let id = issue(&tickets, "phone", now);
    assert_eq!(
        tickets.redeem("phone", &id, "Quit", 0, late, UNIX),
        Err(Spent::Unknown)
    );
    // A suspend stops the monotonic clock but not the wall clock.
    let id = issue(&tickets, "phone", now);
    let woke = UNIX + i64::from(LIFETIME_SECONDS);
    assert_eq!(
        tickets.redeem("phone", &id, "Quit", 0, now, woke),
        Err(Spent::Unknown)
    );
    // A wall clock set back is not a fresh ticket either.
    let id = issue(&tickets, "phone", now);
    assert_eq!(
        tickets.redeem("phone", &id, "Quit", 0, now, UNIX - 1),
        Err(Spent::Unknown)
    );
}

#[test]
fn a_device_holds_a_few_tickets_and_unpairing_drops_them() {
    let tickets = Tickets::default();
    let now = Instant::now();
    let first = issue(&tickets, "phone", now);
    for _ in 1..MAX_PER_DEVICE {
        issue(&tickets, "phone", now);
    }
    let other = issue(&tickets, "laptop", now);
    let newest = issue(&tickets, "phone", now);
    assert_eq!(tickets.open("phone"), MAX_PER_DEVICE);
    assert_eq!(
        tickets.redeem("phone", &first, "Quit", 0, now, UNIX),
        Err(Spent::Unknown)
    );
    tickets.forget("phone");
    assert_eq!(
        tickets.redeem("phone", &newest, "Quit", 0, now, UNIX),
        Err(Spent::Unknown)
    );
    assert_eq!(
        tickets.redeem("laptop", &other, "Quit", 0, now, UNIX),
        Ok(Confirmed::Quit)
    );
}
