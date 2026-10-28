//! Search Everywhere's All and Text tabs, Find in Folder, and the folders a
//! project excludes from search.
use super::*;
use std::time::Duration;

/// A window searching a checkout with `src/lib.rs` and a README that both
/// mention `alpha`, opened in `mode` on `scope`.
pub(super) fn opened<'a>(
    dir: &tempfile::TempDir,
    mode: Mode,
    scope: Option<&str>,
    cx: &'a mut TestAppContext,
) -> (Entity<HerdrWindow>, &'a mut VisualTestContext) {
    std::fs::write(dir.path().join("README.md"), "Alpha and beta\n").unwrap();
    let (view, cx) = window(cx, Some(dir.path()));
    let scope = scope.map(str::to_owned);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_code_search_in(mode, scope, window, cx)
        })
    });
    cx.run_until_parked();
    (view, cx)
}

/// Waits out the pause before a text search, then for the search.
pub(super) fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
}

fn lines(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Vec<(String, u32)> {
    search(view, cx, |code| {
        (0..code.lines.hits.len())
            .map(|row| {
                (
                    code.lines.path(row).unwrap().to_owned(),
                    code.lines.hits[row].line,
                )
            })
            .collect()
    })
}

#[gpui::test]
fn the_text_tab_finds_lines_and_opens_at_one(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = opened(&dir, Mode::Text, None, cx);
    cx.simulate_input("alpha");
    settle(cx);
    assert_eq!(
        lines(&view, cx),
        [("README.md".to_owned(), 1), ("src/lib.rs".to_owned(), 1)]
    );
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("code-search-row-1").is_some());
    // Match case leaves the README's capital out.
    cx.update(|_, cx| view.update(cx, |view, cx| view.toggle_text_option(Toggle::Case, cx)));
    settle(cx);
    assert_eq!(lines(&view, cx), [("src/lib.rs".to_owned(), 1)]);
    // A bad regex says why instead of searching.
    cx.update(|_, cx| view.update(cx, |view, cx| view.toggle_text_option(Toggle::Regex, cx)));
    cx.simulate_input("(");
    settle(cx);
    search(&view, cx, |code| assert!(code.lines.error.is_some()));
    cx.simulate_keystrokes("backspace");
    settle(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.activate_code_search(0, true, window, cx)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        let code = view.code_views.values().next().unwrap();
        assert_eq!(code.shown(cx).0, 1);
        assert!(code.editor.read(cx).path().ends_with("src/lib.rs"));
    });
}

#[gpui::test]
fn find_in_folder_searches_only_that_folder(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = opened(&dir, Mode::Text, Some("src"), cx);
    cx.simulate_input("alpha");
    settle(cx);
    assert_eq!(lines(&view, cx), [("src/lib.rs".to_owned(), 1)]);
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("code-search-scope").is_some());
    cx.update(|_, cx| view.update(cx, |view, cx| view.clear_code_search_scope(cx)));
    settle(cx);
    assert_eq!(lines(&view, cx).len(), 2, "the whole project again");
}

#[gpui::test]
fn all_lists_files_and_symbols_and_tab_cycles_through_every_tab(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = opened(&dir, Mode::All, None, cx);
    cx.simulate_input("beta");
    cx.run_until_parked();
    let kinds = search(&view, cx, |code| {
        code.hits.iter().map(|hit| hit.of).collect::<Vec<_>>()
    });
    assert!(kinds.contains(&Mode::Symbols), "struct Beta");
    let target = search(&view, cx, |code| {
        let symbol = code
            .hits
            .iter()
            .find(|hit| hit.of == Mode::Symbols)
            .unwrap();
        code.target(symbol).unwrap()
    });
    assert_eq!(target.line, Some(3));
    // From All, Tab visits every tab once and comes back round.
    for &expected in Mode::ALL.iter().cycle().skip(1).take(Mode::ALL.len()) {
        cx.simulate_keystrokes("tab");
        search(&view, cx, |code| assert_eq!(code.mode, expected));
    }
}

#[gpui::test]
fn an_excluded_folder_is_left_out_of_every_tab(cx: &mut TestAppContext) {
    let dir = checkout();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    cx.update(|cx| crate::search_scope::Exclusions::toggle(cx, &root, "src"));
    let (view, cx) = opened(&dir, Mode::Files, None, cx);
    let files = search(&view, cx, |code| {
        code.hits
            .iter()
            .map(|hit| code.index.as_ref().unwrap().files()[hit.item].clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(files, ["README.md"]);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.set_code_search_mode(Mode::Text, window, cx)
        })
    });
    cx.simulate_input("alpha");
    settle(cx);
    assert_eq!(lines(&view, cx), [("README.md".to_owned(), 1)]);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.set_code_search_mode(Mode::Symbols, window, cx)
        })
    });
    cx.run_until_parked();
    search(&view, cx, |code| {
        assert!(code.hits.is_empty(), "lib.rs's definitions too")
    });
}

#[gpui::test]
fn the_trigram_index_narrows_later_searches_to_the_same_lines(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = opened(&dir, Mode::Text, None, cx);
    cx.simulate_input("alpha");
    settle(cx);
    let first = lines(&view, cx);
    // The first keystroke started the index; the next search uses it.
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("a");
    settle(cx);
    assert_eq!(lines(&view, cx), first);
    search(&view, cx, |code| {
        assert!(code.lines.indexed);
        assert_eq!(code.lines.searched, 2, "only the files holding it are read");
    });
}
