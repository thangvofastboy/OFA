//! Appearance › Custom colors: a swatch writes the part's colour, and Reset
//! takes it back to the theme's.
use super::*;
use crate::config::{
    colors::{ColorKey, Hex},
    preferences::Preference,
};
use crate::settings_window::controls::preferences::PreferenceIo;
use std::sync::{Arc, Mutex};

#[gpui::test]
fn a_swatch_sets_a_part_and_reset_clears_it(cx: &mut TestAppContext) {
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
        view.section = Section::Theme;
        cx.notify();
    });
    cx.simulate_resize(size(px(960.), px(4000.)));
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    };
    draw(cx);
    assert!(cx.debug_bounds("theme-custom-colors").is_some());
    assert!(cx.debug_bounds("theme-color-accent-current").is_some());
    // Nothing chosen yet: no Reset.
    assert!(cx.debug_bounds("theme-color-accent-reset").is_none());
    let swatch = cx.debug_bounds("theme-color-accent-ec4899").unwrap();
    cx.simulate_click(swatch.center(), Default::default());
    cx.run_until_parked();
    assert_eq!(
        edits.lock().unwrap().pop(),
        Some(Preference::Color(ColorKey::Accent, Some(0xec4899)))
    );

    view.update(cx, |view, cx| {
        view.config.colors.accent = Some(Hex(0xec4899));
        cx.notify();
    });
    draw(cx);
    let reset = cx.debug_bounds("theme-color-accent-reset").unwrap();
    cx.simulate_click(reset.center(), Default::default());
    cx.run_until_parked();
    assert_eq!(
        edits.lock().unwrap().pop(),
        Some(Preference::Color(ColorKey::Accent, None))
    );
}
