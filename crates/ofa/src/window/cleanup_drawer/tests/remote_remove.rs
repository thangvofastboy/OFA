//! A removal on an SSH device the person at the computer confirmed: the
//! dialog names the device and every item, exactly those items go to the
//! device with its pane folders and the scan's Docker pin, and the report
//! says what each became, the device's free space before and after, and
//! keeps what the device may or may not have removed apart.
use super::{
    remote::{
        DEVICE, DEVICE_ID, DEVICE_PANE, DOCKER_DAEMON, DOCKER_HOST, Sent, dev_row, device,
        image_id, records, scan_answer, scan_device, ssh_window, update,
    },
    *,
};
use crate::cleanup::{
    Outcome, Reason, RemoteFailure, RemoteItem, RemoteTrigger, RemoveError, RemoveProgress,
    Selection, Skipped, Target,
};
use removal::{Requester, Wire};

static BUSY_SLOT: Slot = Slot::new();
static NAMES_SLOT: Slot = Slot::new();
static NO_ID_SLOT: Slot = Slot::new();
static SENDS_SLOT: Slot = Slot::new();
static PARTLY_SLOT: Slot = Slot::new();
static ROOT_SLOT: Slot = Slot::new();
static TOOLS_SLOT: Slot = Slot::new();

/// A scan offering yarn's cache, a dangling image and the build cache, all
/// ticked, with 1 GiB free.
fn offered() -> Vec<u8> {
    let (yarn, yarn_path) = dev_row("yarn");
    scan_answer(
        "1048576",
        &[
            &["S", &yarn],
            &["R", &yarn, &yarn_path, "7", "9", "12", "0"],
            &["P", DOCKER_HOST, DOCKER_DAEMON],
            &["I", &image_id(1), "4096"],
            &["B", "2MB (100%)"],
        ],
    )
}

/// The request lines naming items, in the order sent.
fn item_lines(input: &str) -> Vec<String> {
    input
        .lines()
        .filter(|line| matches!(line.split(' ').next(), Some("D" | "M" | "C")))
        .map(str::to_owned)
        .collect()
}

/// The request line a chosen item becomes, as the device must receive it.
fn line_of(n: usize, item: &cleanup::Item) -> String {
    let Target::Remote(found) = item.target() else {
        panic!("not the device's: {item:?}");
    };
    match found {
        RemoteItem::DevCache {
            file,
            kib,
            path,
            row,
            ..
        } => {
            let (number, _) = fixtures::remote_row(row);
            format!("D {n} {number} {} {} {kib} {path}", file.dev, file.ino)
        }
        RemoteItem::Image { id, kib } => format!("M {n} {kib} {id}"),
        RemoteItem::BuildCache { kib } => format!("C {n} {kib}"),
    }
}

/// Asks to remove what is ticked and confirms it, removing through a fake
/// device that answers `answer`; the drawer is put away at once, so the
/// scan after the run waits rather than reach any device.
fn confirm(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    slot: &'static Slot,
    sent: Sent,
    answer: impl FnMut(&str) -> Vec<u8> + Send + 'static,
) {
    update(view, cx, |view, window, cx| {
        view.ask_cleanup_removal(cx);
        let run = move |selection: Selection, job: &Job<'_, Option<RemoveProgress>>| -> Outcome {
            let mut run = device(sent, answer);
            cleanup::remove_remote_through(selection, &mut run, job.cancel_flag())
        };
        view.confirm_cleanup_removal_with(slot, run, Wire::LIVE, window, cx);
        view.leave_cleanup_drawer(Leave::MakeRoom, cx);
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.summary.is_some())
        })
    });
}

/// Each item sent removed, but the yarn cache, which a program now uses;
/// then 2 GiB free.
fn removes_all_but_yarn(input: &str) -> Vec<u8> {
    let mut out = records(&[&["U", "Linux"]]);
    for line in item_lines(input) {
        let fields: Vec<&str> = line.split(' ').collect();
        let n = fields[1];
        out.extend(records(&[&["S", n]]));
        let end: &[&str] = match fields[0] {
            "D" => &["E", n, "in_use", "0"],
            "M" | "C" => &["E", n, "done", fields[2]],
            _ => unreachable!(),
        };
        out.extend(records(&[end]));
    }
    out.extend(records(&[&["F", "2097152"]]));
    out
}

#[gpui::test]
fn the_confirmation_names_the_device_and_every_item(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &NAMES_SLOT, Sent::default(), offered());
    update(&view, cx, |view, _, cx| view.ask_cleanup_removal(cx));
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
    assert!(cx.debug_bounds("cleanup-confirm-device-items").is_some());
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        assert!(drawer.confirming);
        let listing = drawer.listing().unwrap();
        let chosen = listing.chosen();
        assert_eq!(chosen.len(), 3, "yarn, the image and the build cache");
        assert_eq!(
            super::super::remote::confirm_title(listing),
            trf("Delete {} items on {}?", &[&chosen.len(), &DEVICE])
        );
    });
}

#[gpui::test]
fn a_confirmed_removal_sends_exactly_the_listed_items_to_the_device(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &SENDS_SLOT, Sent::default(), offered());
    let listed: Vec<String> = view.read_with(cx, |view, _| {
        let listing = view.cleanup_drawer.as_ref().unwrap().listing().unwrap();
        listing
            .chosen()
            .iter()
            .enumerate()
            .map(|(n, item)| line_of(n, item))
            .collect()
    });
    let sent = Sent::default();
    confirm(&view, cx, &SENDS_SLOT, sent.clone(), removes_all_but_yarn);
    let inputs = sent.lock().unwrap().clone();
    assert_eq!(inputs.len(), 1, "one batch: the user's runs take 256");
    let input = &inputs[0];
    assert_eq!(item_lines(input), listed, "what the dialog listed, no more");
    assert!(input.starts_with(&format!(
        "O {DEVICE_PANE}\nP {DOCKER_HOST} {DOCKER_DAEMON}\n"
    )));
    assert!(input.ends_with("Z\n"));
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let summary = drawer.summary.as_ref().unwrap();
        // The image's 4096 bytes round up to 4 KiB; the build cache's 2 MB
        // is 1954 KiB as Docker counts it.
        assert!(summary.freed.bytes > 0);
        assert!(summary.unconfirmed.is_empty());
        assert_eq!(
            summary.skipped,
            [(dev_row("yarn").1, tr("It is in use again").to_owned())]
        );
        let space = summary.report.space.as_ref().unwrap();
        assert_eq!(space.mounts.len(), 1);
        let mount = &space.mounts[0];
        assert_eq!(mount.label, format!("{DEVICE}:~"));
        assert_eq!(mount.before, bytes_text(1 << 30));
        assert_eq!(mount.after, bytes_text(2 << 30));
    });
}

#[gpui::test]
fn what_the_device_may_have_removed_is_neither_removed_nor_left(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &PARTLY_SLOT, Sent::default(), offered());
    // The first item goes; the device stops after starting the second.
    let answer = |_: &str| {
        records(&[
            &["U", "Linux"],
            &["S", "0"],
            &["E", "0", "done", "12"],
            &["S", "1"],
        ])
    };
    confirm(&view, cx, &PARTLY_SLOT, Sent::default(), answer);
    view.read_with(cx, |view, _| {
        let summary = view.cleanup_drawer.as_ref().unwrap().summary.as_ref().unwrap();
        let unsure = tr(
            "The SSH device stopped before saying what became of it: it may already be gone. Scan again to see.",
        );
        assert_eq!(summary.unconfirmed.len(), 2, "{:?}", summary.unconfirmed);
        assert!(summary.unconfirmed.iter().all(|(_, why)| why == unsure));
        assert!(summary.stayed.iter().all(|(_, why)| why != unsure));
        assert!(summary.skipped.is_empty());
        // No `F` came: the space line settles with nothing to compare.
        let space = summary.report.space.as_ref().unwrap();
        assert!(space.mounts.is_empty());
    });
    // A run the person confirmed is never kept in the automatic history.
    assert!(crate::housekeeping::run::take_pending().is_empty());
}

#[gpui::test]
fn a_device_refusing_the_whole_run_says_why_for_each_item(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &TOOLS_SLOT, Sent::default(), offered());
    let answer = |_: &str| records(&[&["U", "Linux"], &["W", "tools"]]);
    confirm(&view, cx, &TOOLS_SLOT, Sent::default(), answer);
    view.read_with(cx, |view, _| {
        let summary = view
            .cleanup_drawer
            .as_ref()
            .unwrap()
            .summary
            .as_ref()
            .unwrap();
        let tools =
            tr("The SSH device lacks GNU rm, stat, ps, id, df, awk or grep in /usr/bin or /bin");
        assert_eq!(summary.skipped.len(), 3);
        assert!(
            summary.skipped.iter().all(|(_, why)| why == tools),
            "{:?}",
            summary.skipped
        );
        assert_eq!(summary.freed.bytes, 0);
    });
}

#[gpui::test]
fn a_device_logging_in_as_root_removes_nothing_and_says_so(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &ROOT_SLOT, Sent::default(), offered());
    let answer = |_: &str| records(&[&["U", "Linux"], &["W", "root"]]);
    confirm(&view, cx, &ROOT_SLOT, Sent::default(), answer);
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let summary = drawer.summary.as_ref().unwrap();
        let root = tr("The SSH device logs in as root; clean up never runs as root");
        assert_eq!(summary.skipped.len(), 3);
        assert!(
            summary.skipped.iter().all(|(_, why)| why == root),
            "{:?}",
            summary.skipped
        );
        assert_eq!(summary.freed.bytes, 0);
    });
}

#[gpui::test]
fn a_busy_cache_is_only_listed_and_the_dialog_names_exactly_what_is_sent(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    let (yarn, yarn_path) = dev_row("yarn");
    let (npm, npm_path) = dev_row("npm");
    // Rows go in the table's order.
    let mut found = vec![(yarn, yarn_path, "0"), (npm, npm_path, "1")];
    found.sort_by_key(|(row, _, _)| row.parse::<usize>().unwrap());
    let mut fields: Vec<Vec<String>> = Vec::new();
    for (row, path, busy) in &found {
        fields.push(vec!["S".into(), row.clone()]);
        let record = ["R", row, path, "7", "9", "12", busy];
        fields.push(record.iter().map(|field| field.to_string()).collect());
    }
    let fields: Vec<Vec<&str>> = fields
        .iter()
        .map(|record| record.iter().map(String::as_str).collect())
        .collect();
    let fields: Vec<&[&str]> = fields.iter().map(Vec::as_slice).collect();
    scan_device(
        &view,
        cx,
        &BUSY_SLOT,
        Sent::default(),
        scan_answer("64", &fields),
    );
    let (listed, busy) = update(&view, cx, |view, _, cx| {
        // Ticking the whole group, twice to be sure it ends ticked.
        view.toggle_cleanup_group_ticks(rows::Kind::DevCaches, cx);
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        if !drawer
            .listing()
            .unwrap()
            .group_ticked(rows::Kind::DevCaches)
        {
            view.toggle_cleanup_group_ticks(rows::Kind::DevCaches, cx);
        }
        let listing = view.cleanup_drawer.as_ref().unwrap().listing().unwrap();
        let lines: Vec<&rows::Line> = listing
            .groups
            .iter()
            .filter(|group| group.kind == rows::Kind::DevCaches)
            .flat_map(|group| &group.lines)
            .collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        // The table puts npm's row after yarn's or before it; the busy one
        // is the line whose reason says so.
        let npm_line = (*lines.iter().find(|line| line.reason.is_some()).unwrap()).clone();
        assert_eq!(lines.iter().filter(|line| line.item.is_some()).count(), 1);
        let listed: Vec<String> = listing
            .chosen()
            .iter()
            .enumerate()
            .map(|(n, item)| line_of(n, item))
            .collect();
        (listed, npm_line)
    });
    assert_eq!(busy.item, None, "a busy cache cannot be ticked");
    // Nor can a pick tick it: every index offered, only the free one stays.
    let picked = update(&view, cx, |view, _, _| {
        let drawer = view.cleanup_drawer.as_mut().unwrap();
        let Scan::Done(listing) = &mut drawer.scan else {
            panic!("listed");
        };
        let before = listing.ticks();
        let all: Vec<usize> = (0..listing.items().len()).collect();
        listing.apply_ticks(&all);
        let picked = listing.chosen().len();
        // A toggle of each unticked item ticks no busy one either.
        listing.apply_ticks(&[]);
        for &item in &all {
            listing.toggle(item);
        }
        assert_eq!(
            listing.chosen().len(),
            picked,
            "a toggle never ticks a busy cache"
        );
        listing.apply_ticks(&before);
        picked
    });
    assert_eq!(picked, 1);
    assert_eq!(
        busy.reason.as_deref(),
        Some(tr("A program that uses it is running"))
    );
    assert_eq!(listed.len(), 1, "{listed:?}");
    let sent = Sent::default();
    confirm(&view, cx, &BUSY_SLOT, sent.clone(), removes_all_but_yarn);
    let inputs = sent.lock().unwrap().clone();
    assert_eq!(item_lines(&inputs[0]), listed);
}

#[gpui::test]
fn a_device_that_named_no_id_is_only_listed(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    // `offered` without its `N` record.
    let answer: Vec<u8> = {
        let with_id = offered();
        let id = records(&[&["N", DEVICE_ID]]);
        let at = with_id
            .windows(id.len())
            .position(|window| window == id)
            .unwrap();
        [&with_id[..at], &with_id[at + id.len()..]].concat()
    };
    scan_device(&view, cx, &NO_ID_SLOT, Sent::default(), answer);
    update(&view, cx, |view, _, cx| {
        view.toggle_cleanup_group_ticks(rows::Kind::DevCaches, cx);
        view.toggle_cleanup_group_ticks(rows::Kind::Docker, cx);
        let drawer = view.cleanup_drawer.as_mut().unwrap();
        let Scan::Done(listing) = &mut drawer.scan else {
            panic!("listed");
        };
        // An AI pick naming every item ticks none either.
        let every: Vec<usize> = (0..listing.items().len()).collect();
        assert!(!every.is_empty());
        listing.apply_ticks(&every);
        assert!(listing.chosen().is_empty(), "nothing can be ticked");
        // Nor by ticking each item on its own.
        for item in every {
            listing.toggle(item);
        }
        assert!(listing.chosen().is_empty(), "a toggle ticks none either");
        let lines: Vec<&rows::Line> = listing.groups.iter().flat_map(|g| &g.lines).collect();
        assert!(!lines.is_empty());
        assert!(lines.iter().all(|line| line.item.is_none()), "{lines:?}");
        let note = tr("This device cannot be identified, so removal is unavailable.");
        assert_eq!(
            listing.groups[0].notes.first().map(String::as_str),
            Some(note)
        );
    });
}

#[test]
fn a_record_counts_an_unconfirmed_item_neither_removed_nor_left() {
    let item = || fixtures::remote_item(RemoteItem::BuildCache { kib: 1 });
    let skipped = [
        Skipped {
            item: item(),
            reason: Reason::Failed(RemoveError::Remote(RemoteFailure::Unconfirmed)),
        },
        Skipped {
            item: item(),
            reason: Reason::Cancelled,
        },
    ];
    let (stayed, unconfirmed) = super::super::remote::split_unconfirmed(&skipped);
    assert_eq!(stayed.len(), 1, "only what stayed for a reason is left");
    assert_eq!(unconfirmed.len(), 1);
}

#[test]
fn who_removes_on_a_device_and_under_which_trigger() {
    use super::super::remote::device_trigger;
    use crate::{config::AutoScopes, housekeeping::Trigger};
    let scopes = |after_scan, schedule, ssh| AutoScopes {
        after_scan,
        schedule,
        ssh,
    };
    let phone_run_now = Requester::Auto(Trigger::PhoneRunNow {
        device_id: "pixel".into(),
    });
    for on in [scopes(false, false, false), scopes(true, true, true)] {
        assert_eq!(
            device_trigger(&Requester::Desktop, on),
            Some(RemoteTrigger::User)
        );
        // A phone, and a phone's run now, never reach a device.
        assert_eq!(device_trigger(&Requester::Phone("Pixel".into()), on), None);
        assert_eq!(device_trigger(&phone_run_now, on), None);
        assert_eq!(device_trigger(&Requester::Auto(Trigger::RunNow), on), None);
    }
    let after_scan = Requester::Auto(Trigger::AfterScan);
    let schedule = Requester::Auto(Trigger::Schedule);
    // Each needs its own scope and SSH devices.
    for (on, after, scheduled) in [
        (scopes(true, true, false), None, None),
        (scopes(false, false, true), None, None),
        (
            scopes(true, false, true),
            Some(RemoteTrigger::Automatic),
            None,
        ),
        (
            scopes(false, true, true),
            None,
            Some(RemoteTrigger::Automatic),
        ),
    ] {
        assert_eq!(device_trigger(&after_scan, on), after, "{on:?}");
        assert_eq!(device_trigger(&schedule, on), scheduled, "{on:?}");
    }
}

#[test]
fn every_word_of_a_device_is_said_in_the_drawer_s_own_words() {
    use crate::cleanup::RemoteRemoved as Removed;
    let words = [
        Removed::Changed,
        Removed::Endpoint,
        Removed::Failed,
        Removed::Gone,
        Removed::Home,
        Removed::InUse,
        Removed::Link,
        Removed::Marker,
        Removed::Mount,
        Removed::Moved,
        Removed::Name,
        Removed::NotStarted,
        Removed::Open,
        Removed::Owner,
        Removed::Partly,
        Removed::Replaced,
        Removed::Unconfirmed,
        Removed::Writable,
    ];
    let failed = trf("Failed: {}", &[&""]);
    for word in words {
        let Err(reason) = word.reason() else {
            panic!("{word:?} removed nothing");
        };
        let text = reasons::text(&reason);
        assert!(!text.starts_with(&failed), "{word:?}: {text}");
        if let Reason::Failed(error) = &reason {
            assert!(!text.contains(&error.to_string()), "{word:?}: {text}");
        }
    }
    let toolchain = reasons::text(&Reason::Changed(cleanup::Changed::InUse));
    let owner = reasons::text(&Reason::Changed(cleanup::Changed::Owner));
    let said = |word: Removed| reasons::text(&word.reason().unwrap_err());
    // A program of its row runs, or a container uses the image: never
    // "the default toolchain", which only this machine's Rust means.
    assert_ne!(said(Removed::InUse), toolchain);
    assert_ne!(said(Removed::Writable), owner);
    for failure in [
        RemoteFailure::Input,
        RemoteFailure::PaneFolder,
        RemoteFailure::Root,
        RemoteFailure::Tools,
    ] {
        let english = failure.to_string();
        let text = reasons::text(&Reason::Failed(RemoveError::Remote(failure)));
        assert!(
            !text.contains(&english) && !text.starts_with(&failed),
            "{text}"
        );
    }
}
