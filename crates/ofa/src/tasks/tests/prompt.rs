use super::*;
use crate::tasks::prompt::{branch, footer, title};

#[test]
fn a_child_is_told_its_id_role_branch_and_the_report_command() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture
        .spawn("p1", role("design", "Design the dialog"))
        .unwrap();
    let child = fixture.task(2);
    assert_eq!(branch(&child), "ofa/t2-design");
    let footer = footer(&child);
    assert!(footer.contains("You are OFA task 2 (role: design) on branch ofa/t2-design."));
    assert!(footer.contains("Commit your work on this branch"));
    assert!(footer.contains("ofa task report --status done \""));
    assert!(footer.contains("ofa task report --status failed \""));
    let typed = fixture
        .calls()
        .into_iter()
        .find(|call| call.starts_with("agent prompt p2 "))
        .unwrap();
    assert_eq!(
        typed,
        format!(
            "agent prompt p2 Design the dialog\n\n{footer} \
             --wait --until working --until blocked --timeout 15000"
        )
        .replace('\n', "~")
    );
}

#[test]
fn branches_name_the_role_or_else_the_kind() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("codex", "Draw it")).unwrap();
    assert_eq!(branch(&fixture.task(1)), "ofa/t1-supervisor");
    assert_eq!(branch(&fixture.task(2)), "ofa/t2-codex");
}

#[test]
fn a_title_is_the_first_non_blank_line_shortened() {
    assert_eq!(title("\n  Build it  \nthen test"), "Build it");
    assert_eq!(title(&"x".repeat(500)).chars().count(), 120);
    assert_eq!(title(""), "");
}

#[test]
fn the_supervisor_gets_its_goal_limits_roles_and_commands() {
    let fixture = Fixture::new("");
    fixture.root(limits(2, 5, 1));
    let typed = fixture
        .calls()
        .into_iter()
        .find(|call| call.starts_with("agent prompt p1 "))
        .unwrap();
    assert!(typed.contains("You are the supervisor of a task tree in OFA."));
    assert!(typed.contains("You are task 1, the supervisor, on branch ofa/t1-supervisor."));
    assert!(typed.contains("Add CSV export to the reports page"));
    assert!(typed.contains("at most 2 sub-agents running at once, 5 in all, nested 1 deep"));
    assert!(typed.contains("kinds started without approval: claude, codex"));
    assert!(typed.contains("code = claude:sonnet, design = codex, plan = claude:opus"));
    assert!(typed.contains("ofa task spawn [--role ROLE]"));
    assert!(typed.contains("ofa task report --status done|failed"));
}

#[test]
fn the_repository_can_replace_the_supervisor_guidance() {
    let fixture = Fixture::new("");
    std::fs::create_dir_all(fixture.repo.join(".ofa")).unwrap();
    std::fs::write(
        fixture.repo.join(crate::tasks::prompt::SUPERVISOR_FILE),
        "Plan in three steps; always ask review.\n",
    )
    .unwrap();
    fixture.root(limits(3, 12, 2));
    let typed = fixture
        .calls()
        .into_iter()
        .find(|call| call.starts_with("agent prompt p1 "))
        .unwrap();
    assert!(typed.starts_with("agent prompt p1 Plan in three steps; always ask review."));
    assert!(!typed.contains("You are the supervisor of a task tree"));
    // The protocol is always appended.
    assert!(typed.contains("ofa task spawn [--role ROLE]"));
}
