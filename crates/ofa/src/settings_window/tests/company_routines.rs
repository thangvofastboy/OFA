use super::companies::company_page;
use super::*;
use crate::company::{self, Companies, Company, Edit, RoutineField};
use pages::companies::{Field, Tab, edit_for};

fn shop() -> Company {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.toml");
    std::fs::write(
        &path,
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\n[[agents]]\nid = \"ada\"\nname = \"Ada\"\nrole = \"lead\"\n[[routines]]\nname = \"nightly\"\ncron = \"0 2 * * *\"\nenabled = true\nmember = \"ada\"\n[[routines]]\nname = \"weekly\"\ncron = \"0 9 * * MON\"\n",
    )
    .unwrap();
    company::load_file(&path).unwrap()
}

#[gpui::test]
fn the_page_lists_routines_with_their_controls(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Companies::fixture(vec![shop()], Some("shop"))));
    let (page, cx) = company_page(cx);
    page.update(cx, |page, cx| page.open_tab(Tab::Automation, cx));
    cx.simulate_resize(size(px(960.), px(6000.)));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    for selector in [
        "companies-routine-0",
        "companies-routine-1",
        "companies-routine-cron-0",
        "companies-routine-issue-0",
        "companies-routine-who-0",
        "companies-routine-missed-1",
        "companies-routine-add",
        "companies-handoff-new",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
    }
}

#[test]
fn routine_text_is_checked_before_it_is_saved() {
    let company = shop();
    let routine = |field| Field::Routine("nightly".into(), field);
    assert_eq!(
        edit_for(
            &routine(RoutineField::Cron),
            " */30 9-17 * * 1-5 ",
            &company
        ),
        Some(Edit::Routine {
            name: "nightly".into(),
            field: RoutineField::Cron,
            value: Some("*/30 9-17 * * 1-5".into()),
        })
    );
    assert_eq!(
        edit_for(&routine(RoutineField::Cron), "every night", &company),
        None
    );
    assert_eq!(edit_for(&routine(RoutineField::Cron), "", &company), None);
    assert_eq!(
        edit_for(&routine(RoutineField::Name), "weekly", &company),
        None
    );
    assert_eq!(edit_for(&routine(RoutineField::Name), " ", &company), None);
    assert_eq!(
        edit_for(&routine(RoutineField::Model), "--yolo", &company),
        None
    );
    assert_eq!(
        edit_for(&routine(RoutineField::Issue), "", &company),
        Some(Edit::Routine {
            name: "nightly".into(),
            field: RoutineField::Issue,
            value: None,
        })
    );
    assert_eq!(
        edit_for(&Field::NewRoutine, "Dependency review", &company),
        Some(Edit::AddRoutine {
            name: "Dependency review".into(),
            cron: "0 9 * * 1-5".into(),
        })
    );
    assert_eq!(edit_for(&Field::NewRoutine, "nightly", &company), None);
}

#[test]
fn a_handoff_needs_two_members_the_second_able_to_dispatch() {
    use pages::companies::new_handoff;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.toml");
    std::fs::write(
        &path,
        "name = \"Shop\"\n[[roles]]\nid = \"lead\"\ndispatch = true\n[[roles]]\nid = \"watch\"\n[[agents]]\nid = \"ada\"\nrole = \"lead\"\n[[agents]]\nid = \"bob\"\nrole = \"lead\"\n[[agents]]\nid = \"rex\"\nrole = \"watch\"\n[[handoffs]]\nfrom = \"ada\"\nto = \"bob\"\n",
    )
    .unwrap();
    let company = company::load_file(&path).unwrap();
    assert_eq!(
        new_handoff(Some("bob"), Some("ada"), &company),
        Some(Edit::AddHandoff {
            from: "bob".into(),
            to: "ada".into()
        })
    );
    assert_eq!(
        new_handoff(Some("ada"), Some("bob"), &company),
        None,
        "exists"
    );
    assert_eq!(
        new_handoff(Some("ada"), Some("ada"), &company),
        None,
        "itself"
    );
    assert_eq!(
        new_handoff(Some("ada"), Some("rex"), &company),
        None,
        "no dispatch"
    );
    assert_eq!(new_handoff(None, Some("bob"), &company), None);
    assert_eq!(new_handoff(Some("zed"), Some("bob"), &company), None);
}
