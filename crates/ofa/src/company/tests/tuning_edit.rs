use super::*;
use crate::company::{Effort, Mode, Setting};
use std::path::Path;

fn set(text: &str, field: MemberField, value: Option<&str>) -> (String, Company) {
    let edit = Edit::Member {
        id: "ada".into(),
        field,
        value: value.map(str::to_owned),
    };
    edit::edit_text("shop", text, &edit, Path::new("shop.toml")).unwrap()
}

#[test]
fn tuning_settings_are_written_and_removed_in_place() {
    let (text, _) = set(FULL, MemberField::Mode, Some("auto"));
    let (text, _) = set(&text, MemberField::Effort, Some("xhigh"));
    let (text, _) = set(&text, MemberField::Profile, Some("work"));
    let (text, company) = set(&text, MemberField::Skills, Some("loop, simplify, "));
    let ada = company.member("ada").unwrap();
    assert_eq!(ada.tuning.mode, Mode::Auto);
    assert_eq!(ada.tuning.effort, Setting::Fixed(Effort::Xhigh));
    assert_eq!(ada.tuning.profile, Setting::Fixed("work".into()));
    assert_eq!(
        ada.tuning.skills,
        Setting::Fixed(vec!["loop".into(), "simplify".into()])
    );
    // The file's comments survive the edits.
    assert!(text.contains("# The shop's agents."));
    let (text, company) = set(&text, MemberField::Skills, Some("auto"));
    assert_eq!(company.member("ada").unwrap().tuning.skills, Setting::Auto);
    let (text, _) = set(&text, MemberField::Skills, None);
    let (text, _) = set(&text, MemberField::Effort, None);
    let (_, company) = set(&text, MemberField::Mode, None);
    let ada = company.member("ada").unwrap();
    assert_eq!(ada.tuning.skills, Setting::Unset);
    assert_eq!(ada.tuning.effort, Setting::Unset);
    assert_eq!(ada.tuning.mode, Mode::Manual);
}

#[test]
fn the_agent_and_model_can_be_set_to_auto() {
    let (text, _) = set(FULL, MemberField::Kind, Some("auto"));
    let (_, company) = set(&text, MemberField::Model, Some("auto"));
    let ada = company.member("ada").unwrap();
    assert_eq!((ada.kind, ada.model.as_deref()), (None, None));
    assert_eq!(ada.tuning.ai, Setting::Auto);
    assert_eq!(ada.tuning.model, Setting::Auto);
}
