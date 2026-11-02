//! The category list runs group by group, each group's pages together and the
//! groups in their own order, so a new section has one obvious place to go:
//! the end of its group.
use super::*;

#[test]
fn sections_run_group_by_group_with_general_leading_behaviour() {
    let groups: Vec<_> = Section::ALL.iter().map(|section| section.group()).collect();
    let mut grouped = groups.clone();
    grouped.sort_by_key(|group| Group::ALL.iter().position(|candidate| candidate == group));
    assert_eq!(groups, grouped);
    // General stays first in Behaviour, as the catch-all people look in when
    // they do not know where a setting lives.
    let behaviour = Section::ALL
        .iter()
        .find(|section| section.group() == Group::Behaviour);
    assert_eq!(behaviour, Some(&Section::General));
}

/// Linear and Discord live on Integrations and Extensions on Plugins: the
/// list leaves them out, and every section it leaves out has a page in it.
#[test]
fn merged_sections_have_a_page_in_the_list() {
    for section in [Section::Linear, Section::Discord, Section::Extensions] {
        assert!(!Section::ALL.contains(&section), "{section:?}");
        assert!(Section::ALL.contains(&section.page()), "{section:?}");
    }
    for section in Section::ALL {
        assert_eq!(section.page(), *section);
    }
}

#[gpui::test]
fn choosing_linear_opens_integrations_with_linear_on_it(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    cx.simulate_resize(size(px(960.), px(4000.)));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.select_section(Section::Linear, window, cx)
        });
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.section, Section::Integrations)
    });
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("settings-section-linear").is_some());
    assert!(cx.debug_bounds("settings-section-discord").is_some());
}
