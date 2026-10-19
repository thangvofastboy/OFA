use super::*;
use crate::teleport::AgentKind;

fn apply(text: &str, edit: Edit) -> Result<(String, Company)> {
    edit::edit_text("shop", text, &edit, Path::new("shop.toml"))
}

const ROUTINES: &str = r#"name = "Shop"

[[roles]]
id = "lead"

[[agents]]
id = "ada"
role = "lead"

# Every night.
[[routines]]
name = "nightly"
cron = "0 2 * * *"
enabled = true
catch_up = "once"
repo = "~/src/shop"
issue = "label:ready"
prompt = "Triage new issues"
member = "ada"
persona = "code-reviewer"
kind = "codex"
model = "gpt-5"
host = "builder"
"#;

#[test]
fn routines_load_every_dispatch_setting() {
    let company = parse(ROUTINES).unwrap();
    let routine = company.routine("nightly").unwrap();
    assert!(routine.enabled);
    assert_eq!(routine.catch_up, CatchUp::Once);
    assert_eq!(routine.cron.text(), "0 2 * * *");
    let template = &routine.template;
    assert_eq!(template.repo.as_deref(), Some("~/src/shop"));
    assert_eq!(template.issue.as_deref(), Some("label:ready"));
    assert_eq!(template.prompt, "Triage new issues");
    assert_eq!(template.member.as_deref(), Some("ada"));
    assert_eq!(template.persona, Some("code-reviewer"));
    assert_eq!(template.kind, Some(AgentKind::Codex));
    assert_eq!(template.model.as_deref(), Some("gpt-5"));
    assert_eq!(template.host.as_deref(), Some("builder"));
    // The minimal form is off, skips missed runs, and has no template.
    let minimal = parse("[[routines]]\nname = \"n\"\ncron = \"@daily\"\n").unwrap();
    assert!(!minimal.routines[0].enabled);
    assert_eq!(minimal.routines[0].catch_up, CatchUp::Skip);
    assert_eq!(minimal.routines[0].template, DispatchTemplate::default());
}

#[test]
fn bad_routines_are_refused_with_their_name() {
    assert!(matches!(
        problem("[[routines]]\nname = \"n\"\ncron = \"61 * * * *\"\n"),
        Problem::InvalidCron { routine, .. } if routine == "n"
    ));
    assert_eq!(
        problem(
            "[[routines]]\nname = \"n\"\ncron = \"@daily\"\n[[routines]]\nname = \"n\"\ncron = \"@hourly\"\n"
        ),
        Problem::DuplicateRoutine {
            routine: "n".into()
        }
    );
    for (line, field, value) in [
        ("member = \"ghost\"", "member", "ghost"),
        ("persona = \"wizard\"", "persona", "wizard"),
        ("kind = \"robot\"", "agent", "robot"),
        ("model = \"-rf\"", "model", "-rf"),
    ] {
        assert_eq!(
            problem(&format!(
                "[[routines]]\nname = \"n\"\ncron = \"@daily\"\n{line}\n"
            )),
            Problem::UnknownRoutineChoice {
                routine: "n".into(),
                field,
                value: value.into(),
            },
            "{line}"
        );
    }
    assert_eq!(
        problem("[[routines]]\nname = \"n\"\ncron = \"@daily\"\ncatch_up = \"twice\"\n"),
        Problem::UnknownValue {
            field: "routines[0].catch_up".into(),
            value: "twice".into(),
            expected: "skip or once",
        }
    );
    assert!(matches!(
        problem("[[routines]]\nname = \"n\"\ncron = \"@daily\"\nwhen = \"now\"\n"),
        Problem::UnknownKey { .. }
    ));
}

#[test]
fn routine_edits_keep_comments_and_are_checked() {
    let (text, company) = apply(
        ROUTINES,
        Edit::AddRoutine {
            name: "weekly".into(),
            cron: "0 9 * * MON".into(),
        },
    )
    .unwrap();
    assert!(text.contains("# Every night."));
    let weekly = company.routine("weekly").unwrap();
    assert!(!weekly.enabled, "a new routine starts off");
    let (text, company) = apply(
        &text,
        Edit::RoutineEnabled {
            name: "weekly".into(),
            enabled: true,
        },
    )
    .unwrap();
    assert!(company.routine("weekly").unwrap().enabled);
    let (text, company) = apply(
        &text,
        Edit::Routine {
            name: "weekly".into(),
            field: RoutineField::Prompt,
            value: Some("Review dependencies".into()),
        },
    )
    .unwrap();
    assert_eq!(
        company.routine("weekly").unwrap().template.prompt,
        "Review dependencies"
    );
    let (text, company) = apply(
        &text,
        Edit::Routine {
            name: "nightly".into(),
            field: RoutineField::Issue,
            value: None,
        },
    )
    .unwrap();
    assert_eq!(company.routine("nightly").unwrap().template.issue, None);
    // A schedule that does not parse never reaches the file.
    assert!(matches!(
        apply(
            &text,
            Edit::Routine {
                name: "nightly".into(),
                field: RoutineField::Cron,
                value: Some("every night".into()),
            },
        ),
        Err(Error::Invalid {
            problem: Problem::InvalidCron { .. },
            ..
        })
    ));
    let (text, company) = apply(
        &text,
        Edit::Routine {
            name: "nightly".into(),
            field: RoutineField::Name,
            value: Some("night shift".into()),
        },
    )
    .unwrap();
    assert!(company.routine("night shift").is_some());
    let (_, company) = apply(&text, Edit::RemoveRoutine("night shift".into())).unwrap();
    assert_eq!(company.routines.len(), 1);
    assert!(matches!(
        apply(ROUTINES, Edit::RemoveRoutine("ghost".into())),
        Err(Error::Shape { .. })
    ));
}

#[test]
fn a_routine_may_show_a_digest_instead_of_dispatching() {
    use crate::company::RoutineAction;
    let text = |action: &str| {
        format!("name = \"S\"\n[[routines]]\nname = \"daily\"\ncron = \"0 18 * * *\"\n{action}\n")
    };
    let routine = |action: &str| parse(&text(action)).map(|c| c.routine("daily").unwrap().action);
    assert_eq!(routine("").unwrap(), RoutineAction::Dispatch);
    assert_eq!(
        routine("action = \"dispatch\"").unwrap(),
        RoutineAction::Dispatch
    );
    assert_eq!(
        routine("action = \"digest\"").unwrap(),
        RoutineAction::Digest
    );
    assert!(routine("action = \"email\"").is_err());
}
