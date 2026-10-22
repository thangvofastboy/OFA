#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;
use core::prelude::v1::test;

#[test]
fn default_tab_is_overview() {
    let tab = GuideTab::default();
    assert_eq!(tab, GuideTab::Overview);
}

#[test]
fn key_bindings_contain_close_actions() {
    let bindings = key_bindings();
    assert_eq!(bindings.len(), 2);
    let expected_close = if cfg!(target_os = "linux") {
        "ctrl-W"
    } else {
        "cmd-W"
    };
    assert_eq!(bindings[0].keystrokes()[0].to_string(), expected_close);
    assert_eq!(bindings[1].keystrokes()[0].to_string(), "escape");
}

#[gpui::test]
fn appearance_and_window_lifecycle(cx: &mut TestAppContext) {
    let config = Config::default();
    let theme = Theme::default();
    cx.update(|cx| set_appearance(&config, &theme, cx));

    cx.update(|cx| {
        let appearance = cx.default_global::<Appearance>();
        assert_eq!(appearance.config.terminal.family, config.terminal.family);
        open(cx);
    });

    cx.run_until_parked();

    cx.update(|cx| {
        let handle = cx.default_global::<UserGuideWindowHandle>().0;
        assert!(handle.is_some());
        handle
            .unwrap()
            .update(cx, |view, _window, cx| {
                assert_eq!(view.tab, GuideTab::Overview);
                view.select_tab(GuideTab::Terminal, cx);
                assert_eq!(view.tab, GuideTab::Terminal);
            })
            .expect("Window should be accessible");
    });
}
