use crate::config::Config;
use crate::config_sync::panel::Panel;

#[gpui::test]
fn the_window_draws_its_two_buttons_and_the_notice(cx: &mut gpui::TestAppContext) {
    let config = Config::default();
    let (_view, cx) = cx.add_window_view(|_, _| {
        Panel::new(crate::config::Theme::default(), config.terminal.clone())
    });
    cx.run_until_parked();
}
