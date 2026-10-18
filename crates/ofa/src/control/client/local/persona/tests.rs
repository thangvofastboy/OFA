use super::*;
use crate::control::client::{exit, status};

#[test]
fn list_names_every_persona_without_bodies() {
    let output = persona(&PersonaCommand::List).unwrap();
    assert_eq!(output.status, 0);
    let listed = output.json.as_array().unwrap();
    assert_eq!(listed.len(), personas::all().len());
    for (row, persona) in listed.iter().zip(personas::all()) {
        assert_eq!(row["id"], persona.id);
        assert_eq!(row["name"], persona.name);
        assert_eq!(row["description"], persona.description);
        assert!(row.get("body").is_none(), "bodies are for `show`");
        assert!(output.text.contains(persona.id));
    }
    assert_eq!(output.text.lines().count(), personas::all().len());
}

#[test]
fn show_prints_the_body_and_carries_it_in_json() {
    let reviewer = personas::find("code-reviewer").unwrap();
    let output = persona(&PersonaCommand::Show("code-reviewer".into())).unwrap();
    assert_eq!(output.status, 0);
    assert_eq!(output.text, reviewer.body.trim_end());
    assert_eq!(output.json["id"], "code-reviewer");
    assert_eq!(output.json["body"], reviewer.body);
    assert_eq!(output.json["name"], "Code Reviewer");
}

#[test]
fn an_unknown_id_is_not_found() {
    let Err(error) = persona(&PersonaCommand::Show("nope\u{1b}[31m".into())) else {
        panic!("an unknown id must fail");
    };
    assert_eq!(status(&error), exit::NOT_FOUND);
    match error {
        crate::Error::ControlRejected { code, message } => {
            assert_eq!(code, ErrorCode::NotFound);
            assert!(!message.contains('\u{1b}'), "the id is shown safely");
        }
        other => panic!("unexpected {other:?}"),
    }
}
