use super::*;
use crate::browser::Shown;

fn selected(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext, id: TabId) -> Option<TileKey> {
    view.read_with(cx, |view, _| view.agents_grid.pages[&id].selected.clone())
}

fn page_focused(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext, id: TabId) -> bool {
    cx.update(|window, cx| {
        view.read(cx).agents_grid.pages[&id]
            .focus
            .is_focused(window)
    })
}

#[gpui::test]
fn arrows_home_end_and_enter_work_the_grid(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    draw(cx);
    assert!(page_focused(&view, cx, id));

    cx.simulate_keystrokes("right");
    assert_eq!(selected(&view, cx, id), Some(key("local", "p0")));
    cx.simulate_keystrokes("end");
    assert_eq!(selected(&view, cx, id), Some(key("local", "p1")));
    cx.simulate_keystrokes("home");
    assert_eq!(selected(&view, cx, id), Some(key("local", "p0")));

    cx.simulate_keystrokes("enter");
    draw(cx);
    let shown = cx.update(|_, cx| {
        let view = view.read(cx);
        view.group_shown(view.primary_group().unwrap(), cx)
    });
    assert_eq!(shown, Shown::Terminal, "Enter opened p0's tab");
    view.read_with(cx, |view, _| assert_eq!(view.agents_grid.origin, Some(id)));
}

#[gpui::test]
fn the_grid_takes_the_keyboard_back_when_a_menu_closes(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    draw(cx);
    assert!(page_focused(&view, cx, id));

    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.menu.page = Some(crate::menu::Page::Menu);
            window.focus(&view.menu.focus, cx);
        })
    });
    poll(&view, cx, false);
    assert!(!page_focused(&view, cx, id));
    cx.update(|window, cx| view.update(cx, |view, cx| view.dismiss_menu(window, cx)));
    poll(&view, cx, false);
    assert!(page_focused(&view, cx, id), "back on the grid");

    cx.simulate_keystrokes("down");
    assert_eq!(selected(&view, cx, id), Some(key("local", "p0")));
}

#[gpui::test]
fn a_terminal_that_took_the_keyboard_keeps_it(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    // The user went to the terminal without a menu: the grid leaves it.
    cx.update(|window, cx| view.update(cx, |view, cx| window.focus(&view.focus, cx)));
    poll(&view, cx, false);
    poll(&view, cx, false);
    assert!(!page_focused(&view, cx, id));
}

#[gpui::test]
fn the_menu_bar_hands_the_keyboard_back_to_the_grid(cx: &mut gpui::TestAppContext) {
    let (view, cx) = window(cx);
    open(&view, cx);
    let id = page_id(&view, cx);
    poll(&view, cx, false);
    draw(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_application_menu(Some(0), window, cx)
        })
    });
    poll(&view, cx, false);
    assert!(!page_focused(&view, cx, id));
    cx.update(|window, cx| view.update(cx, |view, cx| view.dismiss_menu(window, cx)));
    poll(&view, cx, false);
    assert!(page_focused(&view, cx, id));
}
