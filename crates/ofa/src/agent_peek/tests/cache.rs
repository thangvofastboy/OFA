use super::*;
use crate::agent_peek::{
    cache::{MAX_ENTRIES, TTL},
    clip::clip,
};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn key(boot: &str, pane: &str) -> Key {
    Key {
        boot_id: boot.into(),
        endpoint_id: "local".into(),
        pane_id: pane.into(),
    }
}

#[test]
fn a_fresh_preview_is_not_read_again() {
    let cache = Cache::default();
    let start = Instant::now();
    let read = |text: &'static str, at| {
        cache
            .read_through(key("b", "p"), at, || Ok::<_, Error>(clip(text)))
            .unwrap()
    };
    assert_eq!(read("one", start).rows, ["one"]);
    assert_eq!(
        read("two", start + TTL - Duration::from_millis(1)).rows,
        ["one"]
    );
    assert_eq!(read("two", start + TTL).rows, ["two"]);
}

#[test]
fn a_failed_read_is_not_kept() {
    let cache = Cache::default();
    let now = Instant::now();
    let failed = cache.read_through(key("b", "p"), now, || Err(Error::Deadline));
    assert!(matches!(failed, Err(Error::Deadline)));
    assert!(cache.get(&key("b", "p"), now).is_none());
}

#[test]
fn the_oldest_entry_makes_room() {
    let cache = Cache::default();
    let start = Instant::now();
    let at = |i: usize| start + Duration::from_millis(i as u64);
    for i in 0..=MAX_ENTRIES {
        cache.insert(key("b", &i.to_string()), clip("x"), at(i));
    }
    let now = at(MAX_ENTRIES);
    assert!(cache.get(&key("b", "0"), now).is_none());
    for i in 1..=MAX_ENTRIES {
        assert!(cache.get(&key("b", &i.to_string()), now).is_some(), "{i}");
    }
}

#[test]
fn a_new_boot_drops_what_the_old_one_left() {
    let cache = Cache::default();
    let now = Instant::now();
    let other = Key {
        endpoint_id: "box".into(),
        ..key("old", "p")
    };
    cache.insert(key("old", "p"), clip("x"), now);
    cache.insert(other.clone(), clip("y"), now);
    cache.insert(key("new", "q"), clip("z"), now);
    assert!(cache.get(&key("old", "p"), now).is_none());
    assert!(cache.get(&other, now).is_some());
}

#[test]
fn a_slow_read_from_before_a_restart_undoes_nothing() {
    let cache = Cache::default();
    let start = Instant::now();
    let later = start + Duration::from_millis(1);
    cache.insert(key("new", "p"), clip("new"), later);
    cache.insert(key("old", "p"), clip("old"), start);
    assert_eq!(cache.get(&key("new", "p"), later).unwrap().rows, ["new"]);
    assert!(cache.get(&key("old", "p"), later).is_none());
}

#[test]
fn the_cache_is_free_while_a_preview_is_being_read() {
    let cache = Cache::default();
    let now = Instant::now();
    let (started, reading) = mpsc::channel();
    let (finish, finished) = mpsc::channel::<()>();
    let (looked, done) = mpsc::channel();
    thread::scope(|scope| {
        let cache = &cache;
        scope.spawn(move || {
            cache.read_through(key("b", "slow"), now, || {
                started.send(()).unwrap();
                let _ = finished.recv_timeout(Duration::from_secs(5));
                Ok::<_, Error>(clip("x"))
            })
        });
        reading.recv_timeout(Duration::from_secs(5)).unwrap();
        scope.spawn(move || {
            cache.insert(key("b", "other"), clip("y"), now);
            looked.send(cache.get(&key("b", "other"), now)).unwrap();
        });
        let other = done.recv_timeout(Duration::from_secs(2));
        finish.send(()).unwrap();
        assert!(other.unwrap().is_some());
    });
}
