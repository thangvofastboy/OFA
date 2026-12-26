//! Slot values: argument rules 1 and 2, and the Custom row.
use super::*;

#[test]
fn a_profile_switch_renders_with_swap_before_the_name() {
    let swap = rendered("profile.swap", &["work"]).unwrap();
    assert_eq!(swap.text, "/profile swap work");
    assert_eq!(swap.danger, Danger::None);
    assert!(swap.idle_only);
}

#[test]
fn a_name_that_could_change_the_command_is_refused() {
    let refused = |value: &str| rendered("profile.swap", &[value]).unwrap_err();
    for value in [
        "delete x",
        "x --force",
        "a\"b",
        "a b",
        "a\tb",
        "",
        "é",
        "a/b",
    ] {
        assert!(
            matches!(refused(value), Error::Word { slot: "name" }),
            "{value:?}"
        );
    }
    for value in ["-x", "--force", "--project"] {
        assert!(
            matches!(refused(value), Error::LeadingDash { slot: "name" }),
            "{value:?}"
        );
    }
    assert!(matches!(refused(&"a".repeat(65)), Error::Word { .. }));
    assert!(rendered("profile.swap", &[&"a".repeat(64)]).is_ok());
}

#[test]
fn a_subcommand_word_is_not_a_name() {
    for value in ["list", "delete", "api-key", "LIST", "import"] {
        assert!(
            matches!(
                rendered("profile.delete", &[value]),
                Err(Error::ReservedWord { slot: "name", .. })
            ),
            "{value:?}"
        );
    }
    // Each group bans its own words: `team` is a /tutien command, not a profile one.
    assert!(matches!(
        rendered("tutien.find", &["team"]),
        Err(Error::ReservedWord { .. })
    ));
    assert!(rendered("profile.delete", &["team"]).is_ok());
}

#[test]
fn values_must_match_the_slots() {
    assert!(matches!(
        rendered("profile.swap", &[]),
        Err(Error::MissingValue { slot: "name" })
    ));
    assert!(matches!(
        rendered("profile.swap", &["a", "b"]),
        Err(Error::ExtraValue {
            row: "profile.swap"
        })
    ));
    assert!(matches!(
        rendered("profile.list", &["x"]),
        Err(Error::ExtraValue { .. })
    ));
}

#[test]
fn a_number_is_digits_inside_its_range() {
    assert_eq!(
        rendered("mods.timer", &["30"]).unwrap().text,
        "/mods timer 30"
    );
    for value in ["0", "1441", "99999999999"] {
        assert!(
            matches!(
                rendered("mods.timer", &[value]),
                Err(Error::NumberRange {
                    min: 1,
                    max: 1440,
                    ..
                })
            ),
            "{value:?}"
        );
    }
    for value in ["", "abc", "+5", "-5", "3.5", " 5", "٣"] {
        assert!(
            matches!(
                rendered("mods.timer", &[value]),
                Err(Error::NotANumber { .. })
            ),
            "{value:?}"
        );
    }
}

#[test]
fn a_choice_is_one_of_its_options() {
    assert_eq!(
        rendered("profile.auto_toggle", &["on"]).unwrap().text,
        "/profile auto on"
    );
    assert!(matches!(
        rendered("profile.auto_toggle", &["maybe"]),
        Err(Error::NotAChoice { slot: "state", .. })
    ));
    assert!(matches!(
        rendered("profile.auto_toggle", &["ON"]),
        Err(Error::NotAChoice { .. })
    ));
}

#[test]
fn prose_is_one_plain_line_after_a_fixed_subcommand() {
    let note = rendered("mods.note_add", &["  call Lan về {text} tối nay  "]).unwrap();
    // Trimmed, and a brace in the prose is text, never another slot.
    assert_eq!(note.text, "/mods note call Lan về {text} tối nay");
    // A note is kept, so its text is confirmed first.
    assert_eq!(note.danger, Danger::Confirm);
    assert_eq!(
        rendered("mods.find", &["error"]).unwrap().danger,
        Danger::None
    );
    let limit = "a".repeat(200);
    assert!(rendered("mods.todo_add", &[&limit]).is_ok());
    assert!(matches!(
        rendered("mods.todo_add", &[&"a".repeat(201)]),
        Err(Error::ProseLength { max: 200, .. })
    ));
    for value in [
        "two\nlines",
        "carriage\rreturn",
        "bell\u{7}",
        "tab\there",
        "del\u{7f}",
        "line\u{2028}separator",
        "a \"quote\"",
        "back\\slash",
        "mention @file",
    ] {
        assert!(
            matches!(
                rendered("mods.rule_add", &[value]),
                Err(Error::ProseCharacter { slot: "text" })
            ),
            "{value:?}"
        );
    }
    for value in ["", "   "] {
        assert!(matches!(
            rendered("mods.find", &[value]),
            Err(Error::Empty { slot: "text" })
        ));
    }
}

#[test]
fn the_persona_prose_follows_the_custom_persona_id() {
    let persona = rendered("tutien.persona_custom", &["hiền và lười"]).unwrap();
    assert_eq!(persona.text, "/tutien persona tuy-chinh hiền và lười");
}

#[test]
fn custom_types_ascii_words_and_is_always_destructive() {
    let delete = rendered("profile.custom", &["delete   x"]).unwrap();
    assert_eq!(delete.text, "/profile delete x");
    assert_eq!(delete.danger, Danger::Destructive);
    // Rule 1's bans do not apply: a leading dash or a subcommand word is the point.
    let list = rendered("profile.custom", &["list --sort 5h"]).unwrap();
    assert_eq!(list.text, "/profile list --sort 5h");
    assert_eq!(list.danger, Danger::Destructive);
    let mods = rendered("mods.custom", &["theme nord"]).unwrap();
    assert_eq!(mods.text, "/mods theme nord");
    assert_eq!(mods.danger, Danger::Destructive);
}

#[test]
fn custom_refuses_secret_commands_in_any_case() {
    for value in [
        "api-key p k",
        "API-KEY p k",
        " add-token x",
        "webhook set x",
        "sync push",
        "run work -- sh",
    ] {
        assert!(
            matches!(
                rendered("profile.custom", &[value]),
                Err(Error::Excluded { .. })
            ),
            "{value:?}"
        );
    }
    assert!(matches!(
        rendered("mods.custom", &["check make"]),
        Err(Error::Excluded { .. })
    ));
    for value in ["dang-nhap a b", "khoa-moi", "lien-ket"] {
        assert!(matches!(
            rendered("tutien.custom", &[value]),
            Err(Error::Excluded { .. })
        ));
    }
}

#[test]
fn custom_splits_on_the_ascii_space_only() {
    // JavaScript `\s` splits on these and Rust `split_whitespace` on some of
    // them, so a word holding one could reach the plugin as two words.
    for value in [
        "\u{feff}api-key p k",
        "list\u{feff}api-key",
        "api-key\u{a0}p",
        "list\tapi-key",
        "list\u{2003}x",
        "a\"b",
        "a/b",
        "x\\",
        "é",
    ] {
        assert!(
            matches!(
                rendered("profile.custom", &[value]),
                Err(Error::CustomWord { .. })
            ),
            "{value:?}"
        );
    }
}

#[test]
fn custom_needs_a_bounded_line() {
    for value in ["", "    "] {
        assert!(matches!(
            rendered("mods.custom", &[value]),
            Err(Error::Empty { .. })
        ));
    }
    assert!(matches!(
        rendered("mods.custom", &[&"a ".repeat(101)]),
        Err(Error::CustomLength { max: 200 })
    ));
}

#[test]
fn custom_keeps_the_idle_rule_of_the_command_it_types() {
    let idle = |id: &str, value: &str| rendered(id, &[value]).unwrap().idle_only;
    // A first word claude-swap does not know is a switch to that profile.
    assert!(idle("profile.custom", "work"));
    assert!(idle("profile.custom", "work --project"));
    assert!(idle("profile.custom", "swap work"));
    assert!(idle("mods.custom", "account work"));
    assert!(idle("tutien.custom", "update"));
    assert!(!idle("profile.custom", "list"));
    assert!(!idle("mods.custom", "stats"));
}
