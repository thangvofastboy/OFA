use super::*;

/// Two lanes picked, Claude then Codex, still composing, personas offered.
fn picked() -> FanOut {
    let mut fan_out = idle();
    assert!(fan_out.toggle(AgentKind::Claude, true));
    assert!(fan_out.toggle(AgentKind::Codex, true));
    assert!(fan_out.toggle_persona_lanes());
    fan_out
}

#[test]
fn personas_are_offered_only_with_the_switch_on() {
    let mut fan_out = idle();
    assert!(fan_out.toggle(AgentKind::Claude, true));
    assert!(!fan_out.persona_lanes, "off by default");
    assert!(!fan_out.set_persona(0, Some("code-reviewer")));
    assert!(!fan_out.toggle_persona_list(0));
    assert!(fan_out.toggle_persona_lanes());
    assert!(fan_out.set_persona(0, Some("code-reviewer")));
    assert!(fan_out.toggle_persona_lanes(), "switching off");
    assert_eq!(fan_out.persona(0), None, "switching off forgets choices");
}

#[test]
fn lanes_have_no_persona_until_one_is_chosen() {
    let fan_out = picked();
    assert_eq!(fan_out.persona(0), None);
    assert_eq!(fan_out.persona(1), None);
    assert_eq!(fan_out.persona(7), None, "a lane past the end has none");
}

#[test]
fn a_chosen_persona_belongs_to_its_lane_only() {
    let mut fan_out = picked();
    assert!(fan_out.set_persona(1, Some("code-reviewer")));
    assert_eq!(fan_out.persona(0), None);
    assert_eq!(fan_out.persona(1), Some("code-reviewer"));
    assert!(fan_out.set_persona(1, None), "clearing is a choice too");
    assert_eq!(fan_out.persona(1), None);
}

#[test]
fn unknown_personas_and_missing_lanes_are_refused() {
    let mut fan_out = picked();
    assert!(!fan_out.set_persona(0, Some("no-such-persona")));
    assert!(!fan_out.set_persona(2, Some("code-reviewer")));
    assert_eq!(fan_out.persona(0), None);
    fan_out.stage = Stage::Launching;
    assert!(
        !fan_out.set_persona(0, Some("code-reviewer")),
        "only while composing"
    );
    assert!(!fan_out.toggle_persona_list(0));
}

#[test]
fn changing_the_picks_clears_choices_that_would_shift_lanes() {
    let mut fan_out = picked();
    assert!(fan_out.set_persona(1, Some("security-engineer")));
    assert!(fan_out.toggle_persona_list(0));
    assert!(fan_out.toggle(AgentKind::Claude, true));
    assert_eq!(fan_out.persona(1), None, "lane 1 is now another Claude");
    assert_eq!(fan_out.persona_list, None);
}

#[test]
fn the_list_opens_for_one_lane_at_a_time() {
    let mut fan_out = picked();
    assert!(fan_out.toggle_persona_list(0));
    assert_eq!(fan_out.persona_list, Some(0));
    assert!(fan_out.toggle_persona_list(1));
    assert_eq!(fan_out.persona_list, Some(1));
    assert!(fan_out.toggle_persona_list(1));
    assert_eq!(fan_out.persona_list, None);
    assert!(fan_out.toggle_persona_list(0));
    assert!(fan_out.set_persona(0, Some("code-reviewer")));
    assert_eq!(fan_out.persona_list, None, "choosing closes the list");
}

#[test]
fn launched_lanes_carry_their_personas() {
    let mut fan_out = picked();
    assert!(fan_out.set_persona(0, Some("test-automation-engineer")));
    // Work is cancelled at once, so the launch thread does nothing real.
    fan_out.work.store(true, Ordering::Release);
    assert!(fan_out.launch("go", 1, |_| None, grant()));
    let personas: Vec<_> = fan_out.lanes.iter().map(|lane| lane.lane.persona).collect();
    assert_eq!(personas, [Some("test-automation-engineer"), None]);
    assert_eq!(fan_out.prompt, "go", "the shared prompt stays as written");
}
