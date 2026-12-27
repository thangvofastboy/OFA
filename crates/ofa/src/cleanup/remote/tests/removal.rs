//! The removal's request and how its answer is read, through a fake
//! runner: no script runs here.
use super::*;
use crate::cleanup::home::FileId;
use docker_mod::DockerPin;
use removal_mod::{AUTO_REMOTE_BATCH, MAX_REMOTE_BATCH, Removed, Trigger, remove_with};
use std::{io::Write, sync::atomic::AtomicBool, time::Duration};

fn dev(row: &'static str, path: &str) -> RemoteItem {
    RemoteItem::DevCache {
        busy: false,
        file: FileId { dev: 7, ino: 9 },
        kib: 12,
        path: path.to_owned(),
        row,
    }
}

fn image(n: u8) -> RemoteItem {
    RemoteItem::Image {
        id: format!("sha256:{}", format!("{n:02x}").repeat(32)),
        kib: 5,
    }
}

fn pin() -> DockerPin {
    DockerPin {
        daemon: "ABCD:EF".to_owned(),
        host: "unix:///run/user/1000/docker.sock".to_owned(),
    }
}

/// What the fake runner saw: one stdin per run.
struct Seen {
    inputs: Vec<String>,
}

/// Runs `items` as the user would, with a runner that answers each run
/// with `answer(run, input)` and then returns `result(run)`.
fn remove(
    items: &[RemoteItem],
    docker: Option<&DockerPin>,
    cancelled: &AtomicBool,
    answer: impl FnMut(usize, &str) -> Vec<u8>,
    result: impl FnMut(usize) -> herdr_client::Result<u64>,
) -> (removal_mod::Removal, Seen) {
    remove_by(Trigger::User, items, docker, cancelled, answer, result)
}

/// [`remove`] started by `trigger`.
fn remove_by(
    trigger: Trigger,
    items: &[RemoteItem],
    docker: Option<&DockerPin>,
    cancelled: &AtomicBool,
    mut answer: impl FnMut(usize, &str) -> Vec<u8>,
    mut result: impl FnMut(usize) -> herdr_client::Result<u64>,
) -> (removal_mod::Removal, Seen) {
    let mut seen = Seen { inputs: Vec::new() };
    let mut runner = |_body: &str,
                      input: &[u8],
                      output: &mut (dyn Write + Send),
                      _limits: herdr_client::ScriptLimits,
                      _stop: &AtomicBool| {
        let input = String::from_utf8(input.to_vec()).unwrap();
        let run = seen.inputs.len();
        let bytes = answer(run, &input);
        seen.inputs.push(input);
        output.write_all(&bytes).map_err(herdr_client::Error::Io)?;
        result(run)
    };
    let removal = remove_with(
        &mut runner,
        &["/home/u/src"],
        Pins {
            device_id: Some(&test_id()),
            docker,
        },
        items,
        trigger,
        Duration::from_secs(60),
        cancelled,
    );
    (removal, seen)
}

/// The answer that removes every item of `input` it sent.
fn all_done(input: &str) -> Vec<u8> {
    let mut out = record(&["U", "Linux"]);
    for line in input.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let kib = match fields[0] {
            "D" => fields[5],
            "M" | "C" => fields[2],
            _ => continue,
        };
        out.extend(record(&["S", fields[1]]));
        out.extend(record(&["E", fields[1], "done", kib]));
    }
    out.extend(record(&["F", "100"]));
    out
}

#[test]
fn the_request_names_each_item_once_and_the_pin_only_for_docker() {
    let not_cancelled = AtomicBool::new(false);
    let items = [
        dev("yarn", "/home/u/.cache/yarn"),
        image(1),
        RemoteItem::BuildCache { kib: 3 },
    ];
    let pin = pin();
    let (removal, seen) = remove(
        &items,
        Some(&pin),
        &not_cancelled,
        |_, input| all_done(input),
        |_| Ok(0),
    );
    let yarn = row("yarn").0;
    assert_eq!(
        seen.inputs,
        [format!(
            "O /home/u/src\nP {} {}\nD 0 {yarn} 7 9 12 /home/u/.cache/yarn\nM 1 5 {}\nC 2 3\nN {TEST_ID}\nZ\n",
            pin.host,
            pin.daemon,
            match &items[1] {
                RemoteItem::Image { id, .. } => id,
                _ => unreachable!(),
            }
        )]
    );
    assert!(removal.stopped.is_none());
    assert_eq!(removal.free_kib, Some(100));
    assert!(
        removal
            .results
            .iter()
            .all(|result| matches!(result, Removed::Done { .. }))
    );
    // Dev caches alone carry no pin.
    let (_, seen) = remove(
        &items[..1],
        Some(&pin),
        &not_cancelled,
        |_, input| all_done(input),
        |_| Ok(0),
    );
    assert!(!seen.inputs[0].contains("\nP "));
}

#[test]
fn what_the_script_could_not_take_safely_is_never_sent() {
    let not_cancelled = AtomicBool::new(false);
    let mut busy = dev("yarn", "/home/u/.cache/yarn");
    if let RemoteItem::DevCache { busy, .. } = &mut busy {
        *busy = true;
    }
    let items = [
        dev("yarn", "/home/u/my cache/yarn"),
        dev("yarn", "relative/yarn"),
        dev("yarn", "/home/u/.cache/y\\arn"),
        dev("yarn", "/home/u/.cache/y\u{200b}arn"),
        dev("no such row", "/home/u/.cache/yarn"),
        busy,
        image(2),
        RemoteItem::Image {
            id: "sha256:short".to_owned(),
            kib: 1,
        },
        RemoteItem::BuildCache { kib: 1 },
    ];
    let mut ran = false;
    let (removal, _) = remove(
        &items[..6],
        None,
        &not_cancelled,
        |_, _| {
            ran = true;
            Vec::new()
        },
        |_| Ok(0),
    );
    assert!(!ran);
    assert_eq!(
        removal.results,
        [
            Removed::Failed,
            Removed::Failed,
            Removed::Failed,
            Removed::Failed,
            Removed::Failed,
            Removed::InUse,
        ]
    );
    // Docker's items without the scan's pin are its endpoint unknown.
    let (removal, _) = remove(
        &items[6..],
        None,
        &not_cancelled,
        |_, _| Vec::new(),
        |_| Ok(0),
    );
    assert_eq!(
        removal.results,
        [Removed::Endpoint, Removed::Endpoint, Removed::Endpoint]
    );
    let pin = pin();
    let (removal, seen) = remove(
        &items[6..],
        Some(&pin),
        &not_cancelled,
        |_, input| all_done(input),
        |_| Ok(0),
    );
    assert_eq!(removal.results[1], Removed::Failed);
    assert!(!seen.inputs[0].contains("short"));
}

#[test]
fn a_large_selection_runs_in_batches_each_pinned() {
    let not_cancelled = AtomicBool::new(false);
    let items: Vec<RemoteItem> = (0..MAX_REMOTE_BATCH + 3)
        .map(|n| image((n % 200) as u8))
        .collect();
    let pin = pin();
    let (removal, seen) = remove(
        &items,
        Some(&pin),
        &not_cancelled,
        |_, input| all_done(input),
        |_| Ok(0),
    );
    assert_eq!(seen.inputs.len(), 2);
    for input in &seen.inputs {
        assert!(input.starts_with(&format!("O /home/u/src\nP {} {}\n", pin.host, pin.daemon)));
    }
    assert_eq!(seen.inputs[0].matches("\nM ").count(), MAX_REMOTE_BATCH);
    assert!(seen.inputs[1].contains("\nM 0 ") && seen.inputs[1].contains("\nM 2 "));
    assert_eq!(removal.results.len(), items.len());
    assert!(
        removal
            .results
            .iter()
            .all(|result| matches!(result, Removed::Done { kib: 5 }))
    );
}

#[test]
fn a_stop_keeps_what_was_removed_and_marks_the_rest() {
    let items = [
        dev("yarn", "/a/yarn"),
        dev("yarn", "/b/yarn"),
        dev("yarn", "/c/yarn"),
    ];
    let cancelled = AtomicBool::new(true);
    let started = |_: usize, _: &str| {
        records(&[
            &["U", "Linux"],
            &["S", "0"],
            &["E", "0", "done", "12"],
            &["H"],
            &["S", "1"],
            &["X", "1"],
        ])
    };
    let (removal, _) = remove(&items, None, &cancelled, started, |_| {
        Err(herdr_client::Error::ScriptCancelled)
    });
    assert_eq!(
        removal.results,
        [
            Removed::Done { kib: 12 },
            Removed::Partly,
            Removed::Unconfirmed
        ]
    );
    assert!(matches!(removal.stopped, Some(Error::Cancelled)));
    // A batch after a stopped one never runs.
    let items: Vec<RemoteItem> = (0..MAX_REMOTE_BATCH + 1)
        .map(|_| dev("yarn", "/a/yarn"))
        .collect();
    let (removal, seen) = remove(&items, None, &cancelled, started, |_| {
        Err(herdr_client::Error::ScriptCancelled)
    });
    assert_eq!(seen.inputs.len(), 1);
    assert_eq!(removal.results[MAX_REMOTE_BATCH], Removed::NotStarted);
}

#[test]
fn a_bad_answer_keeps_what_came_before_it() {
    let not_cancelled = AtomicBool::new(false);
    let items = [
        dev("yarn", "/a/yarn"),
        dev("yarn", "/b/yarn"),
        dev("yarn", "/c/yarn"),
    ];
    let bad: &[&[&[&str]]] = &[
        // Out of order.
        &[&["U", "Linux"], &["S", "1"]],
        // An end for another item than the one started.
        &[&["U", "Linux"], &["S", "0"], &["E", "1", "done", "1"]],
        // A word it does not know.
        &[&["U", "Linux"], &["S", "0"], &["E", "0", "deleted", "1"]],
        // A refusal after an item.
        &[
            &["U", "Linux"],
            &["S", "0"],
            &["E", "0", "done", "1"],
            &["W", "root"],
        ],
        // Anything before uname.
        &[&["S", "0"]],
        // An rm start for an item not started, or twice.
        &[&["U", "Linux"], &["X", "0"]],
        &[&["U", "Linux"], &["S", "0"], &["X", "0"], &["X", "0"]],
    ];
    for answer in bad {
        let (removal, _) = remove(
            &items,
            None,
            &not_cancelled,
            |_, _| records(answer),
            |_| Ok(0),
        );
        assert!(
            matches!(removal.stopped, Some(Error::Output(_))),
            "{answer:?}: {:?}",
            removal.stopped
        );
        assert_eq!(removal.results[2], Removed::Unconfirmed, "{answer:?}");
    }
    let answer: &[&[&str]] = &[
        &["U", "Linux"],
        &["S", "0"],
        &["E", "0", "done", "1"],
        &["S", "1"],
        &["E", "0", "done", "1"],
    ];
    let (removal, _) = remove(
        &items,
        None,
        &not_cancelled,
        |_, _| records(answer),
        |_| Ok(0),
    );
    // Item 1 was started but its rm was not: unconfirmed, not partly.
    assert_eq!(
        removal.results,
        [
            Removed::Done { kib: 1 },
            Removed::Unconfirmed,
            Removed::Unconfirmed
        ]
    );
    // An answer that ends early with no error is not taken as done.
    let answer: &[&[&str]] = &[&["U", "Linux"], &["S", "0"], &["E", "0", "done", "1"]];
    let (removal, _) = remove(
        &items,
        None,
        &not_cancelled,
        |_, _| records(answer),
        |_| Ok(0),
    );
    assert_eq!(
        removal.results,
        [
            Removed::Done { kib: 1 },
            Removed::Unconfirmed,
            Removed::Unconfirmed
        ]
    );
    assert!(matches!(
        removal.stopped,
        Some(Error::Output(parse_mod::Error::Incomplete))
    ));
}

#[test]
fn the_device_s_refusals_are_typed() {
    let not_cancelled = AtomicBool::new(false);
    let items = [dev("yarn", "/a/yarn")];
    for (word, check) in [
        (
            "root",
            (|error: &Error| matches!(error, Error::Root)) as fn(&Error) -> bool,
        ),
        ("input", |error| matches!(error, Error::RefusedRequest)),
        ("tools", |error| matches!(error, Error::Tools)),
    ] {
        let answer: &[&[&str]] = &[&["U", "Linux"], &["W", word]];
        let (removal, _) = remove(
            &items,
            None,
            &not_cancelled,
            |_, _| records(answer),
            |_| Ok(0),
        );
        assert!(removal.stopped.as_ref().is_some_and(check), "{word}");
        assert_eq!(removal.results, [Removed::NotStarted]);
    }
    let answer: &[&[&str]] = &[&["U", "Darwin"]];
    let (removal, _) = remove(
        &items,
        None,
        &not_cancelled,
        |_, _| records(answer),
        |_| Ok(0),
    );
    assert!(matches!(removal.stopped, Some(Error::NotLinux { .. })));
    assert_eq!(removal.results, [Removed::NotStarted]);
}

#[test]
fn every_word_maps_to_the_drawer_s_reasons() {
    use crate::cleanup::remove::{Changed, Reason};
    assert_eq!(Removed::Done { kib: 3 }.reason().ok(), Some(3));
    let changed = |removed: Removed| match removed.reason() {
        Err(Reason::Changed(changed)) => Some(changed),
        _ => None,
    };
    assert_eq!(changed(Removed::Link), Some(Changed::Link));
    assert_eq!(changed(Removed::Open), Some(Changed::Opened));
    assert_eq!(changed(Removed::InUse), Some(Changed::NoLongerUnused));
    assert_eq!(changed(Removed::Mount), Some(Changed::Mounted));
    assert_eq!(changed(Removed::Marker), Some(Changed::MarkerGone));
    assert_eq!(changed(Removed::Replaced), Some(Changed::Replaced));
    assert_eq!(changed(Removed::Endpoint), Some(Changed::Endpoint));
    for removed in [
        Removed::Failed,
        Removed::NotStarted,
        Removed::Partly,
        Removed::Unconfirmed,
    ] {
        assert!(matches!(
            removed.reason(),
            Err(Reason::Failed(crate::cleanup::remove::Error::Remote(_)))
        ));
    }
}

#[test]
fn an_automatic_run_removes_in_small_batches() {
    let not_cancelled = AtomicBool::new(false);
    let items: Vec<RemoteItem> = (0..AUTO_REMOTE_BATCH + 1)
        .map(|_| dev("yarn", "/a/yarn"))
        .collect();
    let (removal, seen) = remove_by(
        Trigger::Automatic,
        &items,
        None,
        &not_cancelled,
        |_, input| all_done(input),
        |_| Ok(0),
    );
    assert_eq!(seen.inputs.len(), 2);
    assert_eq!(seen.inputs[0].matches("\nD ").count(), AUTO_REMOTE_BATCH);
    assert!(seen.inputs.iter().all(|input| input.ends_with("\nZ\n")));
    assert_eq!(removal.results.len(), items.len());
}

#[test]
fn an_rm_that_failed_part_way_is_partly_removed() {
    let not_cancelled = AtomicBool::new(false);
    let items = [dev("yarn", "/a/yarn"), dev("yarn", "/b/yarn")];
    let answer: &[&[&str]] = &[
        &["U", "Linux"],
        &["S", "0"],
        &["X", "0"],
        &["E", "0", "partly", "0"],
        &["S", "1"],
        &["E", "1", "writable", "0"],
        &["F", "9"],
    ];
    let (removal, _) = remove(
        &items,
        None,
        &not_cancelled,
        |_, _| records(answer),
        |_| Ok(0),
    );
    assert!(removal.stopped.is_none());
    assert_eq!(removal.results, [Removed::Partly, Removed::Writable]);
}
