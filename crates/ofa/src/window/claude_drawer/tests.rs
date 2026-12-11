use super::*;
use crate::{
    claude_session::{
        connectors::{Configured, Scope, Transport},
        context::{Head, Tail, Turn, Usage},
        locate::{ConfigDir, ConfigOrigin, Located},
    },
    config::RightBarItem as Item,
    sidebar::layout_tests::{fixture_window, full_draw},
};
use core::prelude::v1::test;
use read::Resolved;

mod apply;
mod ask;
mod mcp;
mod open;
mod rows;

const MODEL: &str = "claude-opus-5-5";

fn target(pane: &str) -> Target {
    Target {
        cwd: Some("/work/app".into()),
        pane_id: pane.into(),
    }
}

fn turn(model: &str, context: u64) -> Turn {
    Turn {
        model: model.into(),
        usage: Usage {
            cache_read: context,
            ..Usage::default()
        },
    }
}

fn tail(model: &str, context: u64) -> Tail {
    Tail {
        compacted: false,
        last: Some(turn(model, context)),
    }
}

/// A made-up session: no file behind any of its paths.
fn gathered(transcript: &str, ambiguous: bool) -> Box<Gathered> {
    Box::new(Gathered {
        activity: Default::default(),
        configured: Configured {
            connectors: vec![Connector {
                name: "db".into(),
                scope: Scope::User,
                status: None,
                transport: Transport::Stdio,
            }],
            notes: Vec::new(),
        },
        fallback: false,
        head: Head {
            compacted: false,
            first: Some(turn(MODEL, 69_000)),
            resumed: false,
        },
        located: Located {
            ambiguous,
            config: ConfigDir {
                dir: "/home/u/.claude".into(),
                origin: ConfigOrigin::Default,
            },
            transcript: transcript.into(),
        },
        memory: (8_000, 3),
        repo: Some("/work/app".into()),
        session_key: Some(transcript.into()),
        skills: (4_700, 5),
        tail: tail(MODEL, 136_500),
    })
}

fn resolved(target: Target, session: Result<Box<Gathered>, NoSession>) -> Read {
    Read {
        found: Found::Resolved(Box::new(Resolved {
            repo: Some("/work/app".into()),
            session,
        })),
        serial: 0,
        target,
    }
}

fn tail_read(target: Target, transcript: &str, tail: Tail) -> Read {
    Read {
        found: Found::Tail {
            activity: Default::default(),
            tail: Some(tail),
            transcript: transcript.into(),
        },
        serial: 0,
        target,
    }
}

/// A drawer showing `pane`, before any read: no task, no thread.
fn drawer_on(pane: &str) -> ClaudeDrawer {
    let mut drawer = ClaudeDrawer::new(Shown::Loading);
    drawer.target = Some(target(pane));
    drawer
}

/// A window with the strip on. Its session is not the local daemon's, so
/// opening the drawer starts no refresh. It has no snapshot, so the drawer
/// follows no pane until a test gives it one.
fn drawer_window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.config.right_bar.show = true;
            view.live.snapshot = None;
        })
    });
    (view, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
}

fn click_item(view: &Entity<HerdrWindow>, item: Item, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.right_bar_click(item, window, cx)));
}

/// Puts a drawer showing `read`'s session on the window, as a local
/// window's refresh would have: for the window's focused pane when its
/// snapshot names one, else for `read`'s own.
fn show(view: &Entity<HerdrWindow>, mut read: Read, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.claude_drawer = Some(drawer_on(&read.target.pane_id));
            view.follow_focused_pane();
            let drawer = view.claude_drawer.as_mut().unwrap();
            if let Some(focused) = &drawer.target {
                read.target = focused.clone();
            } else {
                drawer.target = Some(read.target.clone());
            }
            drawer.apply(read, &mut view.claude_kept);
            cx.notify();
        })
    });
    draw(cx);
}

#[test]
fn apply_updates_activity_from_resolved_and_tail_reads() {
    let mut g = gathered("/tmp/t.jsonl", false);
    g.activity
        .plan
        .push(crate::claude_session::activity::PlanItem {
            content: "Step 1".into(),
            status: crate::claude_session::activity::PlanStatus::Completed,
        });
    let mut drawer = drawer_on("p1");
    let mut kept = Kept::default();
    assert_eq!(
        drawer.apply(resolved(target("p1"), Ok(g)), &mut kept),
        Applied::Fresh
    );
    assert_eq!(drawer.activity.plan.len(), 1);

    let mut next_activity = Activity::default();
    next_activity
        .changed_files
        .push(crate::claude_session::activity::ChangedFile {
            path: "src/lib.rs".into(),
            tool: "Edit".into(),
        });
    let tail_msg = Read {
        found: Found::Tail {
            activity: next_activity,
            tail: Some(tail(MODEL, 140_000)),
            transcript: "/tmp/t.jsonl".into(),
        },
        serial: 1,
        target: target("p1"),
    };
    assert_eq!(drawer.apply(tail_msg, &mut kept), Applied::Fresh);
    assert_eq!(drawer.activity.changed_files.len(), 1);
    assert_eq!(drawer.activity.changed_files[0].path, "src/lib.rs");
}
