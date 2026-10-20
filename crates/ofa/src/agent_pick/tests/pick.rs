use super::*;
use crate::claude_swap::Profile;

fn profile(name: &str, five: Option<f64>) -> Profile {
    Profile {
        disabled: false,
        five_hour: five,
        name: name.into(),
        seven_day: None,
        ..Default::default()
    }
}

fn available() -> Available {
    Available {
        busy_profiles: Vec::new(),
        installed: vec![AgentKind::Codex, AgentKind::Claude],
        profiles: vec![profile("work", Some(70.)), profile("spare", Some(10.))],
        skills: vec![Skill::parse(
            "security-review",
            "---\ndescription: Review security of changes\n---\n",
        )],
    }
}

#[test]
fn the_work_decides_the_level() {
    let cases = [
        ("Fix a typo in the readme", Level::Light),
        ("Add a login form", Level::Normal),
        ("Redesign the storage layer", Level::Heavy),
        ("Typo in the security docs", Level::Heavy),
    ];
    for (title, expected) in cases {
        assert_eq!(level(&work(title)), expected, "{title}");
    }
    let mut labelled = work("Update things");
    labelled.labels = vec!["docs".into()];
    assert_eq!(level(&labelled), Level::Light);
    let mut architect = work("Update things");
    architect.role = "architect".into();
    assert_eq!(level(&architect), Level::Heavy);
}

#[test]
fn a_manual_member_gets_only_what_it_fixes() {
    let mut fixed = member(Tuning::default());
    fixed.model = Some("opus".into());
    let picks = resolve(
        &fixed,
        AgentKind::Claude,
        &work("Redesign storage"),
        &available(),
    );
    assert_eq!(picks.kind, AgentKind::Claude);
    assert_eq!(picks.model.as_deref(), Some("opus"));
    assert_eq!(
        (picks.effort, picks.profile, picks.skills),
        (None, None, vec![])
    );
}

#[test]
fn an_auto_member_gets_a_pick_for_every_unset_setting() {
    let picks = resolve(
        &member(auto()),
        AgentKind::Codex,
        &work("Redesign security storage"),
        &available(),
    );
    assert_eq!(picks.kind, AgentKind::Claude);
    assert_eq!(picks.model.as_deref(), Some("opus"));
    assert_eq!(picks.effort, Some(Effort::High));
    assert_eq!(picks.profile.as_deref(), Some("spare"));
    assert_eq!(picks.skills, ["security-review"]);
}

#[test]
fn fixed_values_beat_auto_and_the_reviewer_thinks_harder() {
    let mut tuning = auto();
    tuning.effort = Setting::Fixed(Effort::Max);
    tuning.profile = Setting::Fixed("work".into());
    tuning.skills = Setting::Fixed(vec!["loop".into()]);
    let mut fixed = member(tuning);
    fixed.kind = Some(AgentKind::Claude);
    let picks = resolve(&fixed, AgentKind::Codex, &work("Add a form"), &available());
    assert_eq!(picks.effort, Some(Effort::Max));
    assert_eq!(picks.profile.as_deref(), Some("work"));
    assert_eq!(picks.skills, ["loop"]);
    assert_eq!(picks.model.as_deref(), Some("sonnet"));
    let mut review = work("Add a form");
    review.reviewer = true;
    let picks = resolve(&member(auto()), AgentKind::Claude, &review, &available());
    assert_eq!(picks.effort, Some(Effort::High));
}

#[test]
fn an_agent_that_is_not_claude_keeps_no_claude_only_settings() {
    let mut tuning = auto();
    tuning.profile = Setting::Fixed("work".into());
    let mut codex = member(tuning);
    codex.kind = Some(AgentKind::Codex);
    let picks = resolve(&codex, AgentKind::Claude, &work("Redesign"), &available());
    assert_eq!(picks.kind, AgentKind::Codex);
    assert_eq!(
        (picks.model, picks.effort, picks.profile, picks.skills),
        (None, None, None, vec![])
    );
}

#[test]
fn an_auto_profile_prefers_one_with_no_agent_running() {
    let mut avail = available();
    avail.busy_profiles = vec!["spare".into()];
    let picks = resolve(
        &member(auto()),
        AgentKind::Claude,
        &work("Add a form"),
        &avail,
    );
    assert_eq!(picks.profile.as_deref(), Some("work"));
    // When every profile is busy the least used is shared.
    avail.busy_profiles = vec!["spare".into(), "work".into()];
    let picks = resolve(
        &member(auto()),
        AgentKind::Claude,
        &work("Add a form"),
        &avail,
    );
    assert_eq!(picks.profile.as_deref(), Some("spare"));
    avail.profiles.clear();
    assert_eq!(
        resolve(&member(auto()), AgentKind::Claude, &work("x y"), &avail).profile,
        None
    );
}

#[test]
fn without_installed_agents_the_fallback_is_used() {
    let mut avail = available();
    avail.installed.clear();
    assert_eq!(
        resolve(&member(auto()), AgentKind::Codex, &work("x y"), &avail).kind,
        AgentKind::Codex
    );
}
