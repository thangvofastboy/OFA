use super::*;
use crate::config::preferences::Preference;
use crate::settings_window::controls::preferences::PreferenceIo;
use std::sync::{Arc, Mutex};

#[gpui::test]
fn show_search_is_on_the_sidebar_page_and_saves_the_opposite(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let edits = Arc::new(Mutex::new(Vec::new()));
    let captured = edits.clone();
    view.update(cx, |view, _| {
        view.controls.preference_io = Some(PreferenceIo {
            write: Arc::new(move |edit| {
                captured.lock().unwrap().push(edit);
                Ok(())
            }),
            load: Arc::new(skill_load),
        });
    });
    cx.simulate_resize(size(px(960.), px(2200.)));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("sidebar-show-search-toggle").is_none());
    for shown in [true, false] {
        view.update(cx, |view, cx| {
            view.section = Section::Sidebar;
            view.config.show_sidebar_search = shown;
            cx.notify();
        });
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
        let switch = cx.debug_bounds("sidebar-show-search-toggle").unwrap();
        cx.simulate_click(switch.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(
            edits.lock().unwrap().pop(),
            Some(Preference::ShowSidebarSearch(!shown))
        );
    }
}

/// Classic's density and row shape are their own controls, shown only while
/// Classic is the layout.
#[gpui::test]
fn classic_sets_its_density_and_rows_apart(cx: &mut TestAppContext) {
    use crate::config::{Density, LayoutMode, Style};
    let (view, cx) = cx.add_window_view(skill_fixture);
    cx.simulate_resize(size(px(960.), px(2200.)));
    view.update(cx, |view, cx| {
        view.section = Section::Sidebar;
        view.config.layout.mode = LayoutMode::new(Density::Normal, Style::Flat);
        cx.notify();
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    };
    draw(cx);
    // Compact, then Rounded, keep the other half of the choice.
    let compact = cx.debug_bounds("sidebar-density-control-0").unwrap();
    cx.simulate_click(compact.center(), Default::default());
    draw(cx);
    let rounded = cx.debug_bounds("sidebar-row-shape-control-1").unwrap();
    cx.simulate_click(rounded.center(), Default::default());
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.config.layout.mode,
            LayoutMode::new(Density::Compact, Style::Rounded)
        );
    });
    view.update(cx, |view, cx| {
        view.config.layout.mode = LayoutMode::Orca;
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("sidebar-density-control-0").is_none());
}
