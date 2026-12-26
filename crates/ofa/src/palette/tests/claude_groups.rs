//! The Claude drawer's chips open the palette on one group's commands.
use super::*;
use crate::claude_commands::Group;

#[test]
fn a_group_query_lists_that_group_alone() {
    let mut entries = Vec::new();
    claude::entries(&mut entries);
    for &group in Group::ALL {
        let query = search::Query::parse(&claude::group_query(group));
        let mut listed: Vec<&str> =
            search::rank(&entries, 0..entries.len(), &query, &mut search::matcher())
                .iter()
                .map(|hit| match entries[hit.index].action {
                    Action::Claude(row) => row.id,
                    _ => panic!("not a Claude row"),
                })
                .collect();
        listed.sort_unstable();
        let mut expected: Vec<&str> = group.rows().iter().map(|row| row.id).collect();
        expected.sort_unstable();
        assert_eq!(listed, expected, "{group:?}");
    }
}

#[gpui::test]
fn opening_a_group_shows_its_query_under_the_claude_filter(cx: &mut TestAppContext) {
    let peer = crate::window::MockPeer::new();
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            peer.prepare(view, cx);
            view.open_claude_group(Group::Mods, window, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        let palette = view.menu.palette.as_ref().unwrap();
        assert_eq!(palette.filter, Filter::Claude);
        assert_eq!(palette.search.read(cx).text(), "'/mods ");
        assert!(!palette.filtered.is_empty());
        for hit in &palette.filtered {
            let Action::Claude(row) = palette.entries[hit.index].action else {
                panic!("not a Claude row");
            };
            assert_eq!(row.group, Group::Mods, "{}", row.id);
        }
    });
}

#[gpui::test]
fn a_row_that_opens_a_board_says_so(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_claude_group(Group::Mods, window, cx)
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    let (board, inline) = view.read_with(cx, |view, _| {
        let palette = view.menu.palette.as_ref().unwrap();
        let opens = |index: usize| match palette.entries[palette.filtered[index].index].action {
            Action::Claude(row) => row.opens_in_pane(),
            _ => panic!("not a Claude row"),
        };
        let shown = palette.filtered.len().min(6);
        (
            (0..shown).find(|&index| opens(index)).unwrap(),
            (0..shown).find(|&index| !opens(index)).unwrap(),
        )
    });
    assert!(
        cx.debug_bounds(format!("palette-row-{board}-in-pane").leak())
            .is_some()
    );
    assert!(
        cx.debug_bounds(format!("palette-row-{inline}-in-pane").leak())
            .is_none()
    );
}
