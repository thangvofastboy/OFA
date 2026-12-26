//! The catalog tables: membership and shape, never a hard-coded count.
use super::*;
use std::collections::HashSet;

fn placeholders(template: &str) -> Vec<&str> {
    template
        .split(' ')
        .filter_map(|part| part.strip_prefix('{')?.strip_suffix('}'))
        .collect()
}

#[test]
fn ids_are_unique_and_name_their_group() {
    let mut seen = HashSet::new();
    for row in all() {
        assert!(seen.insert(row.id), "{} twice", row.id);
        let (group, _) = row.id.split_once('.').unwrap();
        assert_eq!(format!("/{group}"), row.group.prefix(), "{}", row.id);
    }
    for &group in Group::ALL {
        assert!(group.rows().iter().all(|row| row.group == group));
    }
}

#[test]
fn templates_start_with_the_group_and_a_fixed_subcommand() {
    for row in all() {
        let mut words = row.template.split(' ');
        assert_eq!(words.next(), Some(row.group.prefix()), "{}", row.id);
        let subcommand = words.next().unwrap();
        if row.is_custom() {
            continue;
        }
        assert!(!subcommand.starts_with('{'), "{}", row.id);
        assert!(
            row.group.words().subcommands.contains(&subcommand),
            "{}: {subcommand} is not a known first word",
            row.id
        );
    }
}

#[test]
fn every_template_names_its_slots_in_order() {
    for row in all() {
        let names: Vec<_> = row.slots.iter().map(|slot| slot.name).collect();
        assert_eq!(placeholders(row.template), names, "{}", row.id);
    }
}

#[test]
fn prose_and_custom_slots_come_last_on_their_own_rows() {
    for row in all() {
        for (at, slot) in row.slots.iter().enumerate() {
            let last = at + 1 == row.slots.len();
            match slot.kind {
                SlotKind::Prose { max } => {
                    assert!(last && max == 200, "{}", row.id);
                    let subcommand = row.template.split(' ').nth(1).unwrap();
                    assert!(row.group.words().prose.contains(&subcommand), "{}", row.id);
                }
                SlotKind::Custom { .. } => assert!(last && row.slots.len() == 1, "{}", row.id),
                _ => {}
            }
        }
    }
    for &group in Group::ALL {
        let custom: Vec<_> = group.rows().iter().filter(|row| row.is_custom()).collect();
        assert_eq!(custom.len(), 1, "{group:?} has one Custom row");
        assert_eq!(custom[0].section, Section::Custom);
    }
}

#[test]
fn no_row_renders_to_an_excluded_command() {
    for row in all().filter(|row| !row.is_custom()) {
        let values: Vec<_> = row.slots.iter().map(|slot| sample(slot.kind)).collect();
        let text = render(row, &values).unwrap().text;
        let subcommand = text.split(' ').nth(1).unwrap();
        assert!(
            !row.group.words().excluded.contains(&subcommand),
            "{}",
            row.id
        );
    }
}

#[test]
fn choices_are_plain_words_that_pass_rule_one() {
    for row in all() {
        for slot in row.slots {
            let SlotKind::Choice(options) = slot.kind else {
                continue;
            };
            assert!(!options.is_empty(), "{}", row.id);
            for option in options {
                assert!(
                    is_word(option) && !option.starts_with('-'),
                    "{}: {option}",
                    row.id
                );
                assert!(!row.group.words().excluded.contains(option), "{}", row.id);
            }
        }
    }
}

#[test]
fn destructive_confirm_and_idle_rows_follow_the_plan() {
    let danger = |id: &str| {
        let row = row(id);
        let values: Vec<_> = row.slots.iter().map(|slot| sample(slot.kind)).collect();
        render(row, &values).unwrap().danger
    };
    for id in [
        "mods.changelog_write",
        "mods.undo",
        "mods.update",
        "profile.cleanup_force",
        "profile.dedupe",
        "profile.delete",
        "profile.upgrade",
        "tutien.rename",
        "tutien.update",
    ] {
        assert_eq!(danger(id), Danger::Destructive, "{id}");
    }
    for id in [
        "mods.budget_off",
        "mods.unrule",
        "profile.verify",
        "tutien.buy",
        "tutien.craft",
        "tutien.take",
    ] {
        assert_eq!(danger(id), Danger::Confirm, "{id}");
    }
    for &group in Group::ALL {
        for row in group.rows().iter().filter(|row| row.is_custom()) {
            assert_eq!(danger(row.id), Danger::Destructive, "{}", row.id);
        }
    }
    for id in ["profile.list", "mods.changelog", "tutien.status"] {
        assert_eq!(danger(id), Danger::None, "{id}");
    }
}

#[test]
fn word_lists_name_real_first_words() {
    for &group in Group::ALL {
        let words = group.words();
        for entry in words
            .excluded
            .iter()
            .chain(words.destructive)
            .chain(words.confirm)
            .chain(words.excluded_except.iter().map(|(word, _)| word))
            .chain(words.host_desktop)
            .chain(words.idle_only)
            .chain(words.prose)
        {
            let first = entry.split(' ').next().unwrap();
            assert!(words.subcommands.contains(&first), "{group:?}: {entry}");
        }
        assert!(
            words.excluded.iter().all(|word| !word.contains(' ')),
            "{group:?}: an excluded entry is one word"
        );
    }
}

#[test]
fn surfaces_follow_the_plan() {
    for id in [
        "mods.copy",
        "mods.sel",
        "mods.web",
        "profile.folder",
        "profile.web",
        "tutien.web",
    ] {
        assert_eq!(row(id).surface, Surface::HostDesktop, "{id}");
    }
    for id in [
        "mods.accounts",
        "mods.context",
        "mods.dash",
        "mods.monitor",
        "mods.note",
        "mods.prompts",
        "mods.sessions",
        "mods.settings",
        "mods.todo",
        "profile.settings",
        "tutien.pane",
        "tutien.setting",
        "tutien.start",
    ] {
        assert_eq!(row(id).surface, Surface::PaneInteractive, "{id}");
    }
    for id in ["profile.completion", "profile.list"] {
        assert_eq!(row(id).surface, Surface::Inline, "{id}");
    }
}

#[test]
fn a_host_desktop_row_renders_as_host_desktop() {
    for row in all().filter(|row| !row.is_custom()) {
        let values: Vec<_> = row.slots.iter().map(|slot| sample(slot.kind)).collect();
        let rendered = render(row, &values).unwrap();
        if row.surface == Surface::HostDesktop {
            assert!(rendered.host_desktop, "{}", row.id);
        }
    }
    // Shown in the transcript, but a completion script is for this machine.
    assert!(rendered("profile.completion", &[]).unwrap().host_desktop);
    assert!(!rendered("profile.list", &[]).unwrap().host_desktop);
}

#[test]
fn labels_and_sections_are_translated() {
    for row in all() {
        assert_ne!(
            crate::i18n::vietnamese_of(row.label),
            row.label,
            "{}",
            row.id
        );
        assert_ne!(
            crate::i18n::vietnamese_of(row.section.label()),
            row.section.label(),
            "{:?}",
            row.section
        );
    }
    for &group in Group::ALL {
        assert!(!group.label().is_empty());
    }
}

#[test]
fn an_unknown_id_is_refused() {
    assert!(matches!(
        find("profile.nope"),
        Err(Error::UnknownCommand { id }) if id == "profile.nope"
    ));
}
