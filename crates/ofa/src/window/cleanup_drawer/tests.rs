use super::*;
use crate::{
    cleanup::{CacheSize, Docker, DockerItems, Kept, Report, Unavailable, WorktreeState, fixtures},
    config::RightBarItem as Item,
    sidebar::layout_tests::{fixture_window, full_draw},
};
use core::prelude::v1::test;
use std::{path::Path, time::Instant};

mod flow;
mod groups;

/// A report with only Docker filled in.
fn report(docker: Docker) -> Report {
    Report {
        caches: Default::default(),
        docker,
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
        kind: cleanup::Kind::Cargo,
        path: Path::new(root).join(name),
        root: PathBuf::from(root),
        size,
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
