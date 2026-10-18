use super::*;
use std::fs;

fn skill(name: &str, description: &str) -> Skill {
    Skill::parse(
        name,
        &format!("---\nname: {name}\ndescription: {description}\n---\nbody"),
    )
}

#[test]
fn the_description_comes_from_the_front_matter_only() {
    let parsed = Skill::parse(
        "pdf-tools",
        "---\nname: x\ndescription: Merge PDF files\n---\ndescription: ignored",
    );
    assert_eq!(parsed.description_words, ["merge", "pdf", "files"]);
    assert_eq!(parsed.name_words, ["pdf", "tools"]);
    assert!(
        Skill::parse("n", "no front matter")
            .description_words
            .is_empty()
    );
}

#[test]
fn skills_match_on_a_name_word_or_two_description_words_best_first() {
    let skills = [
        skill("pdf-tools", "Work with documents"),
        skill("release", "Publish an OFA release and verify it"),
        skill("loop", "Run a prompt on an interval"),
        skill("security-review", "Review pending changes"),
    ];
    let w = work("Fix pdf export and verify the release");
    assert_eq!(
        rules::match_skills(&w, &skills, 3),
        ["release", "pdf-tools"]
    );
    // One shared description word is not enough.
    assert!(rules::match_skills(&work("Run it"), &skills, 3).is_empty());
    assert_eq!(rules::match_skills(&w, &skills, 1), ["release"]);
}

#[test]
fn installed_skills_are_read_from_the_home_skills_directory() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".claude/skills");
    fs::create_dir_all(dir.join("b-skill")).unwrap();
    fs::create_dir_all(dir.join("a-skill")).unwrap();
    fs::create_dir_all(dir.join("bad name")).unwrap();
    fs::write(
        dir.join("a-skill/SKILL.md"),
        "---\ndescription: Alpha things\n---\n",
    )
    .unwrap();
    fs::write(
        dir.join("b-skill/SKILL.md"),
        "---\ndescription: Beta things\n---\n",
    )
    .unwrap();
    fs::write(dir.join("bad name/SKILL.md"), "---\ndescription: x\n---\n").unwrap();
    let names: Vec<_> = installed_skills(home.path())
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, ["a-skill", "b-skill"]);
    assert!(installed_skills(&home.path().join("none")).is_empty());
}
