use super::{keys::reach_name, saves::font_names, services::describe};
use crate::{keymap::Reach, updater::State};

#[test]
fn every_reach_has_a_stable_name() {
    let reaches = [
        (Reach::Runs, "runs"),
        (Reach::Shadowed, "shadowed"),
        (Reach::Taken, "taken"),
        (Reach::NeedsModifier, "needs_modifier"),
        (Reach::NoPrefix, "no_prefix"),
        (Reach::OverLimit, "over_limit"),
        (Reach::Unsupported, "unsupported"),
    ];
    for (reach, name) in reaches {
        assert_eq!(reach_name(reach), name);
    }
}

#[test]
fn update_states_are_named_with_their_version_or_reason() {
    assert_eq!(
        describe(&State::Disabled("Local build".into())),
        ("disabled", Some("Local build"), None)
    );
    assert_eq!(describe(&State::Checking), ("checking", None, None));
    assert_eq!(
        describe(&State::Available {
            version: "1.2.0".into(),
            notes: "notes".into()
        }),
        ("available", None, Some("1.2.0"))
    );
    assert_eq!(
        describe(&State::Error("offline".into())),
        ("error", Some("offline"), None)
    );
}

#[test]
fn installed_fonts_are_sorted_deduplicated_and_not_filtered_by_face() {
    assert_eq!(
        font_names(["Zed", "Alpha", "Zed", "Mono", " "].map(str::to_owned)),
        vec!["Alpha", "Mono", "Zed"]
    );
}
