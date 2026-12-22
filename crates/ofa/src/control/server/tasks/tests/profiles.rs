//! `task start` checks the supervisor's profile and the tree's allowed
//! profiles as names before the dialog opens; claude-swap itself is asked
//! only when the user confirms there.
use super::*;

#[test]
fn the_allowed_profiles_are_checked_sorted_and_kept_empty() {
    let defaults = || tasks::default_limits(&Tasks::default());
    let draft = |names: &[&str]| LimitsDraft {
        allowed_profiles: Some(names.iter().map(|name| (*name).to_owned()).collect()),
        ..LimitsDraft::default()
    };
    let given = limits(&draft(&["work", "alt", "work"]), defaults()).unwrap();
    assert_eq!(given.allowed_profiles, ["alt", "work"]);
    // Empty allows any enabled profile, as absent does by default.
    assert!(
        limits(&draft(&[]), defaults())
            .unwrap()
            .allowed_profiles
            .is_empty()
    );
    for bad in ["../x", "-x", ".x", "a b", ""] {
        let refused = limits(&draft(&[bad]), defaults()).err().unwrap();
        assert_eq!(code(&refused), ErrorCode::InvalidRequest, "{bad:?}");
    }
}

#[test]
fn the_supervisor_profile_is_auto_or_a_name() {
    assert_eq!(profile(None).unwrap(), None);
    assert_eq!(
        profile(Some("auto")).unwrap(),
        Some(tasks::ProfilePick::Auto)
    );
    assert_eq!(
        profile(Some("work")).unwrap(),
        Some(tasks::ProfilePick::Named("work".into()))
    );
    let config = Tasks::default();
    let bad = StartDraft {
        goal: "g".into(),
        profile: Some("../work".into()),
        ..StartDraft::default()
    };
    let refused = prefill(&bad, &config).err().unwrap();
    assert_eq!(code(&refused), ErrorCode::InvalidRequest);
}
