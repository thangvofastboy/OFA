//! The line under an agent's row with its branch and session title: in every
//! layout it makes the row exactly one line taller, stays inside it, and a
//! click on it opens the agent's pane like the rest of the row.
use super::*;

const TITLE: &str = "Fix the sidebar";

fn set(
    view: &Entity<HerdrWindow>,
    cx: &mut gpui::VisualTestContext,
    change: impl FnOnce(&mut HerdrWindow),
) {
    view.update(cx, |view, cx| {
        change(view);
        cx.notify();
    });
    cx.update(|window, cx| {
        cx.default_global::<TextProbes>().0.clear();
        window.refresh();
        full_draw(window, cx).clear(cx);
    });
}

#[gpui::test]
fn the_extra_line_adds_one_line_in_every_layout(cx: &mut gpui::TestAppContext) {
    use crate::config::LayoutMode;
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        let mut snapshot = snapshot(2);
        snapshot.agents[0].terminal_title = Some(format!("✳ {TITLE}"));
        snapshot.agents[0].terminal_title_stripped = Some(TITLE.into());
        view.live.snapshot = Some(Arc::new(snapshot));
        // The Devices layout lists a host's agents only while it is connected.
        view.live.status = crate::state::ConnectionStatus::Connected;
        view
    });
    cx.simulate_resize(size(px(800.), px(1400.)));
    cx.run_until_parked();
    let line = px(view.read_with(cx, |view, _| {
        super::super::line_height(&view.config.sidebar)
    }));
    let configured: crate::config::AgentLayout =
        toml::from_str(r#"rows = [["state_icon", "workspace"], ["agent"]]"#).unwrap();
    for mode in LayoutMode::ALL {
        for rows in [None, Some(configured.clone())] {
            for width in [160., 320.] {
                let label = format!("{mode:?} {width} configured={}", rows.is_some());
                let layout = rows.clone().unwrap_or_default();
                set(&view, cx, |view| {
                    view.config.layout.mode = mode;
                    view.config.usage.inline = true;
                    view.config.sidebar_layout.agents = layout.clone();
                    view.sidebar_width = Some(width);
                    view.config.show_agent_branches = false;
                    view.config.show_agent_session_titles = false;
                });
                let before = cx
                    .debug_bounds("row-agent-p0")
                    .unwrap_or_else(|| panic!("{label}"));
                assert!(cx.debug_bounds("extra-agent-p0").is_none(), "{label}");

                set(&view, cx, |view| {
                    view.config.show_agent_branches = true;
                    view.config.show_agent_session_titles = true;
                });
                let row = cx
                    .debug_bounds("row-agent-p0")
                    .unwrap_or_else(|| panic!("{label}"));
                assert_eq!(row.size.height - before.size.height, line, "{label}");
                assert_eq!(row.size.width, before.size.width, "{label}");
                let extra = cx.debug_bounds("extra-agent-p0").unwrap();
                assert_eq!(extra.size.height, line, "{label}");
                assert!(
                    extra.top() >= row.top() && extra.bottom() <= row.bottom(),
                    "{label}"
                );
                assert!(extra.right() <= row.right(), "{label}");
                if rows.is_none() {
                    // Herdr's own rows put the agent's name under its place.
                    let name = match mode {
                        LayoutMode::Classic { .. } | LayoutMode::Devices => "detail-agent-p0",
                        _ => "name-agent-p0",
                    };
                    let name = cx.debug_bounds(name).unwrap();
                    assert_eq!(extra.left(), name.left(), "{label}");
                    assert!(extra.top() >= name.bottom(), "{label}");
                }
                cx.update(|_, cx| {
                    let probes = &cx.global::<TextProbes>().0;
                    let (bounds, _, glyphs) = &probes[format!("main · {TITLE}").as_str()];
                    assert!(*glyphs <= bounds.size.width, "{label}");
                });
                // The second agent's workspace has a branch, but its title
                // is unset: the branch alone.
                assert!(cx.debug_bounds("extra-agent-p1").is_some(), "{label}");

                view.update(cx, |view, _| view.pending_navigation = None);
                cx.simulate_click(extra.center(), Modifiers::default());
                view.update(cx, |view, _| {
                    assert_eq!(
                        view.pending_navigation.take(),
                        Some(crate::NavigationTarget::Pane("p0".into())),
                        "{label}"
                    );
                });
            }
        }
    }
}

/// The status word only takes the first line, so the extra line under it
/// runs to the row's end.
#[gpui::test]
fn the_status_word_leaves_the_extra_line_its_width(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(800.), px(900.)));
    cx.run_until_parked();
    set(&view, cx, |view| {
        view.sidebar_width = Some(320.);
        view.config.sidebar_layout.agents = toml::from_str(r#"rows = [["state_text"]]"#).unwrap();
        view.config.usage.inline = false;
        view.config.show_agent_branches = true;
    });
    let status = cx.debug_bounds("status-agent-p0").unwrap();
    let detail = cx.debug_bounds("detail-agent-p0").unwrap();
    let extra = cx.debug_bounds("extra-agent-p0").unwrap();
    assert!(detail.right() <= status.left());
    assert_eq!(extra.left(), detail.left());
    assert_eq!(extra.right(), status.right());
}

/// Status icons center their mark on the row; an extra line keeps it on the
/// row's first line instead.
#[gpui::test]
fn centered_status_marks_stay_on_the_first_line(cx: &mut gpui::TestAppContext) {
    use crate::config::StatusIcons;
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(800.), px(900.)));
    cx.run_until_parked();
    let line = px(view.read_with(cx, |view, _| {
        super::super::line_height(&view.config.sidebar)
    }));
    for icons in StatusIcons::ALL
        .into_iter()
        .filter(|icons| *icons != StatusIcons::Rail)
    {
        for shown in [false, true] {
            set(&view, cx, |view| {
                view.config.status_icons = Some(icons);
                view.config.show_agent_branches = shown;
            });
            cx.run_until_parked();
            cx.update(|window, cx| full_draw(window, cx).clear(cx));
            let mark = cx.debug_bounds("mark-agent-p0").unwrap();
            let column = cx.debug_bounds("column-agent-p0").unwrap();
            if shown {
                let first = column.top() + line;
                assert!(
                    mark.center().y >= column.top() && mark.center().y <= first,
                    "{icons:?}: {mark:?} not on the first line of {column:?}"
                );
            } else {
                assert!(
                    (mark.center().y - column.center().y).abs() <= px(1.),
                    "{icons:?}"
                );
            }
        }
    }
}
