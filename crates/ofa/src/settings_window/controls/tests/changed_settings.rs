//! Configuration › Changed settings lists what the overrides file sets, and
//! Reset takes one key back to its default.
use super::*;
use crate::config::{changed::Changed, preferences::Preference};
use crate::settings_window::controls::preferences::PreferenceIo;
use std::sync::{Arc, Mutex};

#[gpui::test]
fn each_changed_key_resets_on_its_own(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let edits = Arc::new(Mutex::new(Vec::new()));
    let captured = edits.clone();
    view.update(cx, |view, cx| {
        view.controls.preference_io = Some(PreferenceIo {
            write: Arc::new(move |edit| {
                captured.lock().unwrap().push(edit);
                Ok(())
            }),
            load: Arc::new(skill_load),
        });
        view.section = Section::Configuration;
        view.changed = vec![
            Changed {
                path: vec!["smooth_scroll".into()],
                value: "false".into(),
            },
            Changed {
                path: vec!["colors".into(), "dark".into(), "accent".into()],
                value: "\"#6cb6ff\"".into(),
            },
        ];
        cx.notify();
    });
    cx.simulate_resize(size(px(960.), px(3000.)));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("config-changed-0").is_some());
    let reset = cx.debug_bounds("config-changed-1-reset").unwrap();
    cx.simulate_click(reset.center(), Default::default());
    cx.run_until_parked();
    assert_eq!(
        edits.lock().unwrap().pop(),
        Some(Preference::Unset(vec![
            "colors".into(),
            "dark".into(),
            "accent".into()
        ]))
    );
}
