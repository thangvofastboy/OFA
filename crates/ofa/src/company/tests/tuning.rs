use super::*;
use crate::{
    company::{Effort, Mode, Setting},
    teleport::AgentKind,
};

const TUNED: &str = r#"name = "Shop"

[[roles]]
id = "dev"
name = "Developer"

[[agents]]
id = "ada"
role = "dev"
mode = "auto"
kind = "claude"
effort = "high"
skills = ["security-review", "loop"]
profile = "work"

[[agents]]
id = "bob"
role = "dev"
kind = "auto"
model = "auto"
effort = "auto"
skills = "auto"
profile = "auto"

[[agents]]
id = "cy"
role = "dev"
model = "opus"
"#;

#[test]
fn tuning_loads_fixed_auto_and_unset_settings() {
    let company = parse(TUNED).unwrap();
    let ada = company.member("ada").unwrap();
    assert_eq!(ada.kind, Some(AgentKind::Claude));
    assert_eq!(ada.tuning.mode, Mode::Auto);
    assert_eq!(ada.tuning.effort, Setting::Fixed(Effort::High));
    assert_eq!(
        ada.tuning.skills,
        Setting::Fixed(vec!["security-review".into(), "loop".into()])
    );
    assert_eq!(ada.tuning.profile, Setting::Fixed("work".into()));
    assert_eq!(ada.tuning.model, Setting::Unset);
    let bob = company.member("bob").unwrap();
    assert_eq!((bob.kind, bob.model.as_deref()), (None, None));
    assert_eq!(bob.tuning.mode, Mode::Manual);
    for auto in [
        bob.tuning.ai == Setting::Auto,
        bob.tuning.model == Setting::Auto,
        bob.tuning.effort == Setting::Auto,
        bob.tuning.skills == Setting::Auto,
        bob.tuning.profile == Setting::Auto,
    ] {
        assert!(auto);
    }
    // A member that names none of it is exactly as before.
    let cy = company.member("cy").unwrap();
    assert_eq!(cy.model.as_deref(), Some("opus"));
    assert_eq!(cy.tuning, Tuning::default());
}

fn member(extra: &str) -> String {
    format!(
        "name = \"S\"\n[[roles]]\nid = \"dev\"\nname = \"D\"\n[[agents]]\nid = \"a\"\nrole = \"dev\"\n{extra}\n"
    )
}

#[test]
fn bad_tuning_values_are_refused() {
    assert!(matches!(
        problem(&member("mode = \"sometimes\"")),
        Problem::UnknownValue { field, .. } if field.ends_with("mode")
    ));
    assert!(matches!(
        problem(&member("effort = \"extreme\"")),
        Problem::UnknownValue { field, .. } if field.ends_with("effort")
    ));
    assert!(matches!(
        problem(&member("skills = \"all\"")),
        Problem::UnknownValue { field, .. } if field.ends_with("skills")
    ));
    for bad in [
        "profile = \"../x\"",
        "skills = [\"a b\"]",
        "profile = \"-rf\"",
    ] {
        assert!(
            matches!(problem(&member(bad)), Problem::InvalidName { .. }),
            "{bad}"
        );
    }
}
