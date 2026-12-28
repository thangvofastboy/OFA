use super::*;
use crate::{
    cleanup::{CacheSize, Docker, DockerItems, Kept, Report, Unavailable, WorktreeState, fixtures},
    config::RightBarItem as Item,
    sidebar::layout_tests::{fixture_window, full_draw},
};
use core::prelude::v1::test;
use std::{path::Path, time::Instant};

mod ai_pick;
mod answers_kept;
mod artifact_reasons;
mod artifact_ticks;
mod auto_after_scan;
mod background;
mod cached;
mod claim;
mod control;
mod escape;
mod failure;
mod flow;
mod groups;
mod home_groups;
mod indices;
mod notice;
mod open_checkouts;
mod other_drawers;
mod palette;
mod phases;
mod phone_lines;
mod phone_revalidate;
mod phone_run;
mod phone_start;
mod pin;
mod remote;
mod remote_gates;
mod remote_host;
mod remote_pin;
mod remote_remove;
mod remote_scan;
mod remote_summary;
mod remove_flow;
mod report;
mod root_flow;
mod run_now_trigger;
mod run_space;
mod running_confirm;
mod running_ticks;
mod scheduled;
mod scheduled_device;
mod stop_reasons;
mod system_rows;
mod ticks;
mod worktrees;

/// A report with only Docker filled in.
fn report(docker: Docker) -> Report {
    Report {
        caches: Default::default(),
        docker,
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

fn local_docker(items: DockerItems) -> Docker {
    Docker::Local {
        host: "unix:///var/run/docker.sock".into(),
        items,
    }
}

fn worktree(label: &str, path: &str, state: WorktreeState) -> fixtures::Worktree {
    fixtures::Worktree {
        focused: false,
        label: label.into(),
        number: None,
        path: Some(PathBuf::from(path)),
        size: Some(CacheSize::Exact(1 << 20)),
        state,
        workspace: label.into(),
    }
}

fn removable(label: &str, path: &str) -> fixtures::Worktree {
    worktree(label, path, WorktreeState::Removable)
}

fn kept(label: &str, path: &str, kept: Kept) -> fixtures::Worktree {
    worktree(label, path, WorktreeState::Kept(kept))
}

fn cache(root: &str, name: &str, size: CacheSize) -> fixtures::Cache {
    fixtures::Cache {
        busy: false,
        kind: cleanup::Kind::Cargo,
        outside_repo: false,
        path: Path::new(root).join(name),
        root: PathBuf::from(root),
        size,
        walked: false,
    }
}

fn only(groups: &[rows::Group], kind: rows::Kind) -> &rows::Group {
    groups.iter().find(|group| group.kind == kind).unwrap()
}

/// A window with the strip on, in a state no scan runs from: the session is
/// not the local daemon's, so a click opens the drawer with no scan.
fn drawer_window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| view.update(cx, |view, _| view.config.right_bar.show = true));
    (view, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
}

/// Advances the fake clock until `ended` holds, within a bounded wait for
/// the scan's real thread.
#[track_caller]
fn tick_until(cx: &mut VisualTestContext, mut ended: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ended(cx) {
        assert!(
            Instant::now() < deadline,
            "the drawer did not change in time"
        );
        cx.executor().advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
        std::thread::yield_now();
    }
}

/// A scan that offers one of everything removable. Its items, in order:
/// two caches (the first under a pane), an image, a container, the build
/// cache, a volume, a prune, and a workspace worktree.
fn offered() -> Scanned {
    let mut report = report(local_docker(DockerItems {
        build_cache: Some(1 << 20),
        containers: vec![fixtures::Container {
            age: None,
            id: "c1".into(),
            name: "db".into(),
            project: None,
        }],
        images: vec![fixtures::Image {
            id: "sha256:aaaaaaaaaaaa".into(),
            size: Some(1 << 20),
        }],
        volumes: vec![fixtures::Volume {
            name: "pgdata".into(),
            size: Some(1 << 20),
        }],
        ..DockerItems::default()
    }));
    report
        .worktrees
        .workspaces
        .push(removable("done", "/w/done"));
    report.worktrees.prune.push(fixtures::Prune {
        entries: vec!["worktrees/x: gone".into()],
        repo: "/w/app".into(),
    });
    for root in ["/w/app", "/w/lib"] {
        report
            .caches
            .found
            .push(cache(root, "target", CacheSize::Exact(2048)));
    }
    Scanned {
        open: vec![PathBuf::from("/w/app/src")],
        polkit_installed: false,
        report,
    }
}

/// The drawer on [`offered`], scanned under `slot`.
fn open_offered(view: &Entity<HerdrWindow>, slot: &'static Slot, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.start_cleanup_scan(slot, |_| Ok(offered()), window, cx);
        })
    });
    // A refused start never lists anything: say so rather than wait it out.
    view.read_with(cx, |view, _| {
        if let Some(CleanupDrawer {
            scan: Scan::Failed(failure),
            ..
        }) = &view.cleanup_drawer
        {
            panic!("the scan did not start: {failure:?}");
        }
    });
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.listing().is_some())
        })
    });
    // Let the drawer finish sliding in (it times itself by the real clock),
    // so a click at a control's centre lands on the control.
    std::thread::sleep(SLIDE + Duration::from_millis(60));
    draw(cx);
}

fn click_on(cx: &mut VisualTestContext, selector: &'static str) {
    let Some(bounds) = cx.debug_bounds(selector) else {
        panic!("no {selector}");
    };
    cx.simulate_click(bounds.center(), Modifiers::default());
}

/// What is ticked, as the lines name it.
fn ticked_labels(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| {
        let drawer = view.cleanup_drawer.as_ref().unwrap();
        drawer
            .listing()
            .unwrap()
            .chosen()
            .iter()
            .map(|item| rows::label(item.target()))
            .collect()
    })
}

/// The ticked item of the line called `label`.
fn item_of(listing: &Listing, label: &str) -> usize {
    listing
        .groups
        .iter()
        .flat_map(|group| &group.lines)
        .find(|line| line.label == label)
        .and_then(|line| line.item)
        .unwrap()
}
