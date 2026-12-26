use super::key;
use crate::agent_peek::{Error, Peek, Reason};
use crate::agents_grid::{
    TileKey,
    layout::TILE_ROWS,
    refresh::{
        Ask, Candidate, Card, Fence, MAX_READS, Outcome, Preview, Source, Tile, apply, plan, run,
    },
};
use herdr_client::protocol::AgentStatus;
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

fn fence(boot: &str, generation: u64) -> Fence {
    Fence {
        boot_id: boot.into(),
        generation,
    }
}

fn card(status: AgentStatus) -> Card {
    Card {
        host: None,
        name: "agent".into(),
        place: "w".into(),
        status,
    }
}

fn candidate(key: &TileKey, source: Source) -> Candidate {
    Candidate {
        fence: fence("boot", 1),
        key: key.clone(),
        seq: 1,
        source,
        status: AgentStatus::Working,
    }
}

fn local() -> Source {
    Source::Local(PathBuf::from("/run/herdr.sock"))
}

fn tiles(keys: &[TileKey]) -> HashMap<TileKey, Tile> {
    keys.iter()
        .map(|key| (key.clone(), Tile::new(card(AgentStatus::Working))))
        .collect()
}

fn peek(rows: &[&str]) -> Peek {
    Peek {
        rev: rows.len() as u64 * 31 + rows.first().map_or(0, |row| row.len() as u64),
        rows: rows.iter().map(|row| (*row).to_owned()).collect(),
    }
}

fn ask(key: &TileKey) -> Ask {
    Ask {
        api: PathBuf::from("/run/herdr.sock"),
        fence: fence("boot", 1),
        key: key.clone(),
        seq: 1,
        status: AgentStatus::Working,
    }
}

#[test]
fn a_pass_reads_at_most_sixteen_tiles_unread_ones_first() {
    let keys: Vec<TileKey> = (0..20).map(|i| key("a", &format!("p{i}"))).collect();
    let mut held = tiles(&keys);
    let now = Instant::now();
    let candidates = || keys.iter().map(|key| candidate(key, local()));
    let (asks, _) = plan(candidates(), &mut held, now);
    assert_eq!(asks.len(), MAX_READS);
    assert_eq!(asks[0].key, keys[0], "in screen order");

    // The first sixteen are read; the next pass starts with the four left.
    let results = asks
        .into_iter()
        .map(|ask| (ask, Outcome::Read(peek(&["x"]))))
        .collect();
    apply(&mut held, results, |_| Some(fence("boot", 1)), now);
    let later = now + Duration::from_secs(4);
    let (asks, _) = plan(candidates(), &mut held, later);
    let first: Vec<&TileKey> = asks.iter().take(4).map(|ask| &ask.key).collect();
    assert_eq!(first, keys[16..].iter().collect::<Vec<_>>());
}

#[test]
fn a_tile_that_cannot_be_read_says_so_and_is_never_asked_for() {
    let remote = key("ssh", "p1");
    let mut held = tiles(std::slice::from_ref(&remote));
    let now = Instant::now();
    let (asks, changed) = plan([candidate(&remote, Source::None)], &mut held, now);
    assert!(asks.is_empty());
    assert!(changed);
    assert_eq!(held[&remote].preview, Preview::Unavailable);
    let (asks, changed) = plan([candidate(&remote, Source::None)], &mut held, now);
    assert!(asks.is_empty() && !changed);
}

#[test]
fn a_read_is_kept_only_for_the_daemon_it_was_asked_of() {
    let tile = key("a", "p1");
    let mut held = tiles(std::slice::from_ref(&tile));
    let now = Instant::now();
    let (asks, _) = plan([candidate(&tile, local())], &mut held, now);
    let result = |asks: Vec<Ask>| {
        asks.into_iter()
            .map(|ask| (ask, Outcome::Read(peek(&["old"]))))
            .collect::<Vec<_>>()
    };
    // The endpoint reconnected meanwhile.
    assert!(!apply(
        &mut held,
        result(asks.clone()),
        |_| Some(fence("boot", 2)),
        now
    ));
    assert_eq!(held[&tile].preview, Preview::Waiting);
    // Or its daemon restarted.
    assert!(!apply(
        &mut held,
        result(asks.clone()),
        |_| Some(fence("new", 1)),
        now
    ));
    // Or it went.
    assert!(!apply(&mut held, result(asks.clone()), |_| None, now));
    assert!(apply(
        &mut held,
        result(asks),
        |_| Some(fence("boot", 1)),
        now
    ));
    assert!(matches!(&held[&tile].preview, Preview::Rows { rows, .. } if rows[0] == "old"));

    // A restarted daemon starts the tile over.
    let mut restarted = candidate(&tile, local());
    restarted.fence = fence("new", 1);
    let (asks, changed) = plan([restarted], &mut held, now);
    assert!(changed);
    assert_eq!(asks.len(), 1);
    assert_eq!(held[&tile].preview, Preview::Waiting);
}

#[test]
fn only_a_read_that_worked_makes_a_tile_wait_for_its_next_turn() {
    let tile = key("a", "p1");
    let mut held = tiles(std::slice::from_ref(&tile));
    let now = Instant::now();
    let (asks, _) = plan([candidate(&tile, local())], &mut held, now);
    let failed = asks
        .into_iter()
        .map(|ask| (ask, Outcome::Failed(Reason::Unavailable)))
        .collect();
    apply(&mut held, failed, |_| Some(fence("boot", 1)), now);
    let (asks, _) = plan([candidate(&tile, local())], &mut held, now);
    assert_eq!(asks.len(), 1, "a failed read stays due");
    let read = asks
        .into_iter()
        .map(|ask| (ask, Outcome::Read(peek(&["a"]))))
        .collect();
    apply(&mut held, read, |_| Some(fence("boot", 1)), now);
    let (asks, _) = plan([candidate(&tile, local())], &mut held, now);
    assert!(asks.is_empty(), "read just now");
    let (asks, _) = plan(
        [candidate(&tile, local())],
        &mut held,
        now + Duration::from_secs(3),
    );
    assert_eq!(asks.len(), 1, "a working agent is read again");
}

#[test]
fn a_daemon_too_old_for_previews_leaves_the_tile_without_one() {
    let tile = key("a", "p1");
    let mut held = tiles(std::slice::from_ref(&tile));
    let now = Instant::now();
    let (asks, _) = plan([candidate(&tile, local())], &mut held, now);
    let refused = asks
        .into_iter()
        .map(|ask| (ask, Outcome::Failed(Reason::Unsupported)))
        .collect();
    assert!(apply(&mut held, refused, |_| Some(fence("boot", 1)), now));
    assert_eq!(held[&tile].preview, Preview::Unavailable);
    let (asks, _) = plan(
        [candidate(&tile, local())],
        &mut held,
        now + Duration::from_secs(10),
    );
    assert!(asks.is_empty());
}

#[test]
fn a_tile_keeps_its_last_rows_only() {
    let tile = key("a", "p1");
    let mut held = tiles(std::slice::from_ref(&tile));
    let now = Instant::now();
    let (asks, _) = plan([candidate(&tile, local())], &mut held, now);
    let many: Vec<String> = (0..16).map(|i| format!("row {i}")).collect();
    let rows: Vec<&str> = many.iter().map(String::as_str).collect();
    let read = asks
        .into_iter()
        .map(|ask| (ask, Outcome::Read(peek(&rows))))
        .collect();
    apply(&mut held, read, |_| Some(fence("boot", 1)), now);
    let Preview::Rows { rows, .. } = &held[&tile].preview else {
        panic!("rows");
    };
    assert_eq!(rows.len(), TILE_ROWS);
    assert_eq!(rows.last().unwrap(), "row 15");
}

#[test]
fn an_endpoint_that_fails_to_answer_is_not_asked_again_this_pass() {
    let asks = vec![
        ask(&key("a", "p1")),
        ask(&key("a", "p2")),
        ask(&key("b", "p1")),
        ask(&key("b", "p2")),
        ask(&key("c", "p1")),
        ask(&key("c", "p2")),
    ];
    let mut tried = Vec::new();
    let results = run(asks, Instant::now() + Duration::from_secs(5), |ask, _| {
        tried.push(ask.key.clone());
        match (ask.key.endpoint.as_str(), ask.key.pane.as_str()) {
            ("a", _) => Err(Error::Io(std::io::ErrorKind::ConnectionRefused.into())),
            ("b", "p1") => Err(Error::Daemon {
                code: "pane_not_found".into(),
                message: "gone".into(),
            }),
            ("c", _) => Err(Error::Deadline),
            _ => Ok(peek(&["b"])),
        }
    });
    assert_eq!(
        tried,
        [
            key("a", "p1"),
            key("b", "p1"),
            key("b", "p2"),
            key("c", "p1")
        ]
    );
    let outcomes: Vec<String> = results
        .iter()
        .map(|(_, outcome)| match outcome {
            Outcome::Read(_) => "read".to_owned(),
            Outcome::Failed(reason) => format!("{reason:?}"),
            Outcome::HostDown(reason) => format!("host {reason:?}"),
            Outcome::Skipped => "skipped".to_owned(),
        })
        .collect();
    assert_eq!(
        outcomes,
        [
            "Unavailable",
            "host Unavailable",
            "Gone",
            "read",
            "Unavailable",
            "host Unavailable"
        ]
    );
}

#[test]
fn nothing_is_read_past_the_deadline() {
    let mut tried = 0;
    let results = run(vec![ask(&key("a", "p1"))], Instant::now(), |_, _| {
        tried += 1;
        Ok(peek(&["x"]))
    });
    assert_eq!(tried, 0);
    assert!(matches!(results[0].1, Outcome::Skipped));
}

fn read_all(
    held: &mut HashMap<TileKey, Tile>,
    asks: Vec<Ask>,
    at: Instant,
    ok: impl Fn(&Ask) -> bool,
) {
    let results = run(asks, at + Duration::from_secs(60), |ask, _| {
        if ok(ask) {
            Ok(peek(&["fine"]))
        } else {
            Err(Error::Deadline)
        }
    });
    apply(held, results, |_| Some(fence("boot", 1)), at);
}

#[test]
fn a_broken_host_never_starves_a_healthy_one() {
    let mut keys: Vec<TileKey> = (0..20).map(|i| key("broken", &format!("p{i}"))).collect();
    keys.push(key("healthy", "p0"));
    let mut held = tiles(&keys);
    let candidates = || {
        keys.iter()
            .map(|key| candidate(key, local()))
            .collect::<Vec<_>>()
    };
    let healthy = |held: &HashMap<TileKey, Tile>| {
        matches!(held[&key("healthy", "p0")].preview, Preview::Rows { .. })
    };
    let mut at = Instant::now();
    for _ in 0..3 {
        if healthy(&held) {
            break;
        }
        let (asks, _) = plan(candidates(), &mut held, at);
        read_all(&mut held, asks, at, |ask| ask.key.endpoint == "healthy");
        at += Duration::from_secs(3);
    }
    assert!(healthy(&held), "read within a few passes");
    // A broken tile says why it shows nothing.
    assert_eq!(
        held[&key("broken", "p0")].preview,
        Preview::Failed(Reason::Unavailable)
    );
}

#[test]
fn a_hung_tile_does_not_take_every_pass() {
    let hung = key("a", "p1");
    let fine = key("a", "p2");
    let mut held = tiles(&[hung.clone(), fine.clone()]);
    let candidates = || [candidate(&hung, local()), candidate(&fine, local())];
    let mut at = Instant::now();
    // The first pass asks the hung tile first, and its host gives up.
    let (asks, _) = plan(candidates(), &mut held, at);
    assert_eq!(asks[0].key, hung);
    read_all(&mut held, asks, at, |ask| ask.key != hung);
    assert_eq!(
        held[&fine].preview,
        Preview::Failed(Reason::Unavailable),
        "not asked this pass, and says why"
    );
    // The next goes to the other one first.
    at += Duration::from_secs(3);
    let (asks, _) = plan(candidates(), &mut held, at);
    assert_eq!(asks[0].key, fine);
    read_all(&mut held, asks, at, |ask| ask.key != hung);
    assert!(matches!(held[&fine].preview, Preview::Rows { .. }));
}

#[test]
fn a_garbled_answer_ends_the_hosts_pass_but_a_closed_pane_does_not() {
    let asks = vec![
        ask(&key("a", "p1")),
        ask(&key("a", "p2")),
        ask(&key("b", "p1")),
        ask(&key("b", "p2")),
    ];
    let results = run(
        asks,
        Instant::now() + Duration::from_secs(5),
        |ask, _| match (ask.key.endpoint.as_str(), ask.key.pane.as_str()) {
            ("a", _) => Err(Error::Daemon {
                code: "internal".into(),
                message: "boom".into(),
            }),
            ("b", "p1") => Err(Error::Daemon {
                code: "pane_not_found".into(),
                message: "gone".into(),
            }),
            _ => Ok(peek(&["b"])),
        },
    );
    let given_up: Vec<bool> = results
        .iter()
        .map(|(_, outcome)| matches!(outcome, Outcome::HostDown(_)))
        .collect();
    assert_eq!(given_up, [false, true, false, false]);
}

#[test]
fn hung_tiles_on_one_host_leave_the_next_pass_to_another() {
    let mut keys: Vec<TileKey> = (0..3).map(|i| key("a", &format!("p{i}"))).collect();
    keys.push(key("b", "p0"));
    let mut held = tiles(&keys);
    let candidates = || {
        keys.iter()
            .map(|key| candidate(key, local()))
            .collect::<Vec<_>>()
    };
    // Host a hangs until the pass's deadline runs out.
    let pass = |held: &mut HashMap<TileKey, Tile>, at: Instant| {
        let (asks, _) = plan(candidates(), held, at);
        let results = run(
            asks,
            Instant::now() + Duration::from_millis(30),
            |ask, deadline| {
                if ask.key.endpoint == "b" {
                    return Ok(peek(&["b"]));
                }
                std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                Err(Error::Deadline)
            },
        );
        let outcomes: Vec<String> = results
            .iter()
            .map(|(ask, outcome)| match outcome {
                Outcome::Read(_) => format!("{} read", ask.key.pane),
                Outcome::Failed(_) => format!("{} failed", ask.key.pane),
                Outcome::HostDown(_) => format!("{} host", ask.key.pane),
                Outcome::Skipped => format!("{} skipped", ask.key.pane),
            })
            .collect();
        apply(held, results, |_| Some(fence("boot", 1)), at);
        outcomes
    };
    let at = Instant::now();
    // a:p0 eats the pass; a's other tiles are given up and b's runs out.
    assert_eq!(
        pass(&mut held, at),
        ["p0 failed", "p1 host", "p2 host", "p0 skipped"]
    );
    // The next pass reads b first, then a's tiles behind it.
    let next = pass(&mut held, at + Duration::from_secs(3));
    assert_eq!(next[0], "p0 read");
    assert!(matches!(
        held[&key("b", "p0")].preview,
        Preview::Rows { .. }
    ));
    assert_eq!(
        held[&key("a", "p1")].preview,
        Preview::Failed(Reason::Unavailable)
    );
}
