use super::*;
use crate::config::{RightBarItem, preferences::Preference};
use crate::settings_window::controls::preferences::PreferenceIo;
use std::sync::{Arc, Mutex};

#[gpui::test]
fn every_right_bar_icon_has_a_switch_that_saves_the_opposite(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let edits = Arc::new(Mutex::new(Vec::new()));
    let captured = edits.clone();
    view.update(cx, |view, cx| {
        view.controls.preference_io = Some(PreferenceIo {
            write: Arc::new(move |edit| {
                captured.lock().unwrap().push(edit);
                Ok(())
            }),
            // Saving reloads the config, so the bar stays on across the clicks.
            load: Arc::new(|| {
                let mut loaded = skill_load()?;
                loaded.config.right_bar.show = true;
                Ok(loaded)
            }),
        });
        view.section = Section::General;
        view.config.right_bar.show = true;
        cx.notify();
    });
    cx.simulate_resize(size(px(960.), px(6400.)));
    for &item in RightBarItem::ALL {
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
        // Debug selectors are looked up by static name.
        let selector = format!("{}-toggle", item.setting_id()).leak();
        let switch = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(switch.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(
            edits.lock().unwrap().pop(),
            // Each switch saves the opposite of the icon's default.
            Some(Preference::RightBarItem(item, !item.default_shown())),
            "{}",
            item.key()
        );
    }
}
