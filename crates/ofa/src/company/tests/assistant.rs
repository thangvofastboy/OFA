use super::*;
use crate::company::assistant::DEFAULT_MODEL;

#[test]
fn the_assistant_is_off_with_haiku_unless_a_file_says_otherwise() {
    let company = parse("name = \"Shop\"\n").unwrap();
    assert!(!company.assistant.enabled);
    assert_eq!(company.assistant.model(), DEFAULT_MODEL);
    let company = parse("name = \"Shop\"\n[assistant]\nenabled = true\n").unwrap();
    assert!(company.assistant.enabled);
    assert_eq!(company.assistant.model(), "haiku");
    let named = "name = \"Shop\"\n[assistant]\nenabled = true\nmodel = \"claude-haiku-5-5\"\n";
    assert_eq!(parse(named).unwrap().assistant.model(), "claude-haiku-5-5");
}

#[test]
fn a_bad_model_or_unknown_key_is_refused() {
    assert_eq!(
        problem("name = \"Shop\"\n[assistant]\nmodel = \"--dangerous\"\n"),
        Problem::InvalidAssistantModel {
            model: "--dangerous".into()
        }
    );
    assert!(matches!(
        problem("name = \"Shop\"\n[assistant]\nspeed = 1\n"),
        Problem::UnknownKey { .. }
    ));
}
