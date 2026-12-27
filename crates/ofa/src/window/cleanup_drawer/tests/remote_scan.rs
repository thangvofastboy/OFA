//! An SSH device's scan in the drawer: it runs through the device's own
//! script under the scan's slot with only that device's pane folders, is
//! pinned to that device, and lists its two groups, what is not offered
//! there, why anything is missing, and that device's free space.
use super::{
    remote::{
        DEVICE, DEVICE_PANE, DOCKER_DAEMON, DOCKER_HOST, LOCAL_PANE, Sent, dev_row, image_id,
        records, scan_answer, scan_device, ssh_window,
    },
    *,
};
use crate::{
    cleanup::{RemoteError, Target},
    pull_request::Origin,
};

static DISK_SLOT: Slot = Slot::new();
static DRAW_SLOT: Slot = Slot::new();
static LIST_SLOT: Slot = Slot::new();
static FAIL_SLOT: Slot = Slot::new();
static WORDS_SLOT: Slot = Slot::new();

/// A scan offering yarn's cache, npm's while npm runs, a dangling image and
/// the build cache.
fn offered() -> Vec<u8> {
    let (npm, npm_path) = dev_row("npm");
    let (yarn, yarn_path) = dev_row("yarn");
    let image = image_id(1);
    // The rows in the table's order, as the script walks it.
    let mut rows = vec![
        (npm.clone(), vec!["R", &npm, &npm_path, "1", "2", "3", "1"]),
        (
            yarn.clone(),
            vec!["R", &yarn, &yarn_path, "1", "4", "5", "0"],
        ),
    ];
    rows.sort_by_key(|(n, _)| n.parse::<usize>().unwrap());
    let mut answer = scan_answer("1048576", &[]);
    for (n, row) in &rows {
        answer.extend(records(&[&["S", n], row]));
    }
    answer.extend(records(&[
        &["P", DOCKER_HOST, DOCKER_DAEMON],
        &["I", &image, "4096"],
        &["B", "2MB (100%)"],
    ]));
    answer
}

#[gpui::test]
fn a_device_scan_lists_its_two_groups_on_that_device(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    let sent = Sent::default();
    scan_device(&view, cx, &LIST_SLOT, sent.clone(), offered());
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let pin = drawer.pin.as_ref().unwrap();
        assert_eq!(pin.origin, Origin::Ssh(DEVICE.into()));
        assert_eq!(pin.boot_id, "boot-b", "the device's own boot");
        assert_eq!(drawer.title(), format!("Clean up on {DEVICE}"));
        let listing = drawer.listing().unwrap();
        let kinds: Vec<rows::Kind> = listing.groups.iter().map(|group| group.kind).collect();
        assert_eq!(kinds, [rows::Kind::DevCaches, rows::Kind::Docker]);
        let shown = listing.device().unwrap();
        assert_eq!(shown.host, DEVICE);
        assert_eq!(
            shown.docker.as_ref().map(|pin| pin.host.as_str()),
            Some(DOCKER_HOST)
        );
        assert_eq!(
            shown.free_text().as_deref(),
            Some(
                trf(
                    "{} free in the home folder on {}",
                    &[&bytes_text(1 << 30), &DEVICE]
                )
                .as_str()
            )
        );
        // Every item is the device's; npm's cache starts unticked, as npm runs.
        assert!(
            listing
                .items()
                .iter()
                .all(|item| matches!(item.target(), Target::Remote(_)))
        );
        let ticked: Vec<String> = listing
            .chosen()
            .iter()
            .map(|item| rows::label(item.target()))
            .collect();
        let npm = dev_row("npm").1;
        assert!(!ticked.contains(&npm), "{ticked:?}");
        assert!(ticked.contains(&dev_row("yarn").1), "{ticked:?}");
        assert!(ticked.contains(&tr("Build cache").to_owned()), "{ticked:?}");
        let npm_line = listing.groups[0]
            .lines
            .iter()
            .find(|line| line.label == npm)
            .unwrap();
        assert_eq!(
            npm_line.reason.as_deref(),
            Some(tr("A program that uses it is running"))
        );
    });
    // Only the device's pane folders went to it, never this machine's.
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0], format!("O {DEVICE_PANE}\n"));
    assert!(!sent[0].contains(LOCAL_PANE));
}

#[gpui::test]
fn the_drawer_draws_the_device_s_lines(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &DRAW_SLOT, Sent::default(), offered());
    draw(cx);
    for selector in [
        "cleanup-title",
        "cleanup-device-free",
        "cleanup-device-unavailable",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
    }
}

#[gpui::test]
fn the_scan_reads_no_disk_of_this_machine(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(&view, cx, &DISK_SLOT, Sent::default(), offered());
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let mounts = drawer.scan_space.get().unwrap();
        assert_eq!(mounts.len(), 1);
        assert_eq!(mounts[0].mount_point, PathBuf::from(format!("{DEVICE}:~")));
        assert_eq!(mounts[0].available, 1048576 * 1024);
    });
}

#[gpui::test]
fn what_the_scan_could_not_tell_is_said_in_words(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    let (yarn, _) = dev_row("yarn");
    let answer = scan_answer(
        "8",
        &[
            &["W", "ps"],
            &["S", &yarn],
            &["E", &yarn, "owner"],
            &["W", "docker_down"],
        ],
    );
    scan_device(&view, cx, &WORDS_SLOT, Sent::default(), answer);
    view.read_with(cx, |view, _| {
        let listing = view.cleanup_drawer.as_ref().unwrap().listing().unwrap();
        let notes: Vec<&String> = listing.groups.iter().flat_map(|g| &g.notes).collect();
        assert!(notes.iter().any(|note| note.as_str()
            == tr("This device's ps cannot list programs, so every cache counts as in use and cannot be ticked.")));
        assert!(notes
            .iter()
            .any(|note| note.as_str() == trf("Not offered: {} ({})", &[&"yarn", &tr("another user owns it")])));
        assert!(notes
            .iter()
            .any(|note| note.as_str() == tr("Docker on this device is not running or does not answer.")));
        let docker = listing
            .groups
            .iter()
            .find(|group| group.kind == rows::Kind::Docker)
            .unwrap();
        assert_eq!(docker.total, None, "nothing of Docker is counted");
    });
}

#[gpui::test]
fn a_refused_scan_says_why_in_the_user_s_words(cx: &mut TestAppContext) {
    let (view, cx) = ssh_window(cx);
    scan_device(
        &view,
        cx,
        &FAIL_SLOT,
        Sent::default(),
        records(&[&["U", "Darwin"]]),
    );
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        let Scan::Failed(failure) = &drawer.scan else {
            panic!("the scan fails");
        };
        assert!(matches!(
            failure,
            Failure::Scan(cleanup::Error::Remote(RemoteError::NotLinux { .. }))
        ));
        assert_eq!(
            failure.text(),
            tr("Clean up on SSH devices supports Linux hosts for now.")
        );
        assert!(failure.rescans());
    });
}

#[test]
fn every_refusal_of_a_scan_has_its_own_words() {
    use super::super::remote::scan_text;
    let errors = [
        RemoteError::Cancelled,
        RemoteError::NotLinux {
            uname: "Darwin".into(),
        },
        RemoteError::RefusedRequest,
        RemoteError::Root,
        RemoteError::TimedOut,
        RemoteError::Tools,
        RemoteError::Unavailable {
            host: DEVICE.into(),
        },
        RemoteError::UnsafePaneFolder,
    ];
    for error in errors {
        let english = error.to_string();
        let text = scan_text(&cleanup::Error::Remote(error));
        assert_ne!(text, english, "{english} has no words of the drawer's own");
    }
}
