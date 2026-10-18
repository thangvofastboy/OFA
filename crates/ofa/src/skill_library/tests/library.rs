use super::*;
use crate::skill_library::selection::Share;
use std::path::PathBuf;

fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join(".claude")).unwrap();
    home
}

fn skill(home: &tempfile::TempDir, name: &str) -> PathBuf {
    home.path()
        .join(".claude/skills")
        .join(name)
        .join("SKILL.md")
}

#[test]
fn every_entry_has_front_matter_naming_it_and_a_unique_name() {
    let mut seen = std::collections::HashSet::new();
    for entry in ENTRIES {
        assert!(seen.insert(entry.name), "{} twice", entry.name);
        assert!(
            entry
                .text
                .starts_with(&format!("---\nname: {}\n", entry.name)),
            "{}",
            entry.name
        );
        assert!(crate::company::valid_name(entry.name));
        assert!(entry.description().len() > 20, "{}", entry.name);
    }
    for category in Category::ALL {
        assert!(ENTRIES.iter().any(|entry| entry.category == category));
    }
}

#[test]
fn a_category_switches_all_its_skills_and_reports_its_share() {
    let mut selection = Selection::default();
    assert_eq!(selection.share(Category::Testing), Share::None);
    selection.set("tdd-workflow", true).unwrap();
    assert_eq!(selection.share(Category::Testing), Share::Some);
    selection.set_category(Category::Testing, true);
    assert_eq!(selection.share(Category::Testing), Share::All);
    assert_eq!(selection.share(Category::Security), Share::None);
    selection.set_category(Category::Testing, false);
    assert_eq!(selection, Selection::default());
}

#[test]
fn unknown_names_and_categories_are_refused() {
    let mut selection = Selection::default();
    assert!(matches!(
        selection.set("../evil", true),
        Err(Error::NoSkill(_))
    ));
    assert!(matches!(Category::parse("nope"), Err(Error::NoCategory(_))));
    assert_eq!(Category::parse("security").unwrap(), Category::Security);
}

#[test]
fn apply_installs_what_is_on_and_removes_what_is_off() {
    let home = home();
    let mut selection = Selection::default();
    selection.set_category(Category::Security, true);
    assert_eq!(apply(home.path(), &selection).unwrap(), ["security-review"]);
    let text = fs::read_to_string(skill(&home, "security-review")).unwrap();
    assert!(text.starts_with("---\nname: security-review\n"));
    assert!(text.contains(selection::MARKER));

    selection.set_category(Category::Security, false);
    assert!(apply(home.path(), &selection).unwrap().is_empty());
    assert!(!skill(&home, "security-review").exists());
    assert!(!skill(&home, "security-review").parent().unwrap().exists());
}

#[test]
fn a_skill_the_user_wrote_is_never_replaced_or_removed() {
    let home = home();
    let own = skill(&home, "blueprint");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "mine").unwrap();
    let mut selection = Selection::default();
    selection.set("blueprint", true).unwrap();
    apply(home.path(), &selection).unwrap();
    assert_eq!(fs::read_to_string(&own).unwrap(), "mine");
    selection.set("blueprint", false).unwrap();
    apply(home.path(), &selection).unwrap();
    assert_eq!(fs::read_to_string(&own).unwrap(), "mine");
}

#[test]
fn without_an_agent_folder_nothing_is_installed() {
    let home = tempfile::tempdir().unwrap();
    assert!(matches!(
        apply(home.path(), &Selection::default()),
        Err(Error::NoAgentFolder)
    ));
}
