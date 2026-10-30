//! Appearance › Custom colors: a swatch writes the part's colour, and Reset
//! takes it back to the theme's.
use super::*;
use crate::config::{
    colors::{ColorKey, Hex, Scope},
    preferences::Preference,
};
use crate::settings_window::{controls::preferences::PreferenceIo, pages::text_fields::TextKey};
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
        Some(Preference::Color(
            ColorKey::Accent,
            Scope::All,
            Some(0xec4899)
        ))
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
        Some(Preference::Color(ColorKey::Accent, Scope::All, None))
    );
}

#[gpui::test]
fn a_typed_hex_code_sets_a_part_and_bad_text_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let edits = Arc::new(Mutex::new(Vec::new()));
    let captured = edits.clone();
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.controls.preference_io = Some(PreferenceIo {
                write: Arc::new(move |edit| {
                    captured.lock().unwrap().push(edit);
                    Ok(())
                }),
                load: Arc::new(skill_load),
            });
            view.section = Section::Theme;
            view.open_text_fields(window, cx);
        });
    });
    cx.simulate_resize(size(px(960.), px(4000.)));
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    };
    draw(cx);
    let field = cx.debug_bounds("theme-color-surface-hex").unwrap();
    cx.simulate_click(field.center(), Default::default());
    cx.simulate_input("#112233");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        edits.lock().unwrap().pop(),
        Some(Preference::Color(
            ColorKey::Surface,
            Scope::All,
            Some(0x112233)
        ))
    );

    let field = cx.debug_bounds("theme-color-muted-hex").unwrap();
    cx.simulate_click(field.center(), Default::default());
    cx.simulate_input("nope");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(edits.lock().unwrap().is_empty());
    view.read_with(cx, |view, _| {
        assert!(view.text_refused(TextKey::Color(ColorKey::Muted, Scope::All)));
    });
}

#[gpui::test]
fn the_scope_strip_points_the_rows_at_dark_themes(cx: &mut TestAppContext) {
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
        view.config.colors.dark.accent = Some(Hex(0x22c55e));
        cx.notify();
    });
    cx.simulate_resize(size(px(960.), px(4000.)));
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    };
    draw(cx);
    // Every theme sets no accent, so nothing to reset there.
    assert!(cx.debug_bounds("theme-color-accent-reset").is_none());
    let dark = cx.debug_bounds("theme-colors-scope-control-2").unwrap();
    cx.simulate_click(dark.center(), Default::default());
    draw(cx);
    assert!(cx.debug_bounds("theme-color-accent-reset").is_some());
    let swatch = cx.debug_bounds("theme-color-accent-ec4899").unwrap();
    cx.simulate_click(swatch.center(), Default::default());
    cx.run_until_parked();
    assert_eq!(
        edits.lock().unwrap().pop(),
        Some(Preference::Color(
            ColorKey::Accent,
            Scope::Dark,
            Some(0xec4899)
        ))
    );
}
