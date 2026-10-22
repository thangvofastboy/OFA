use crate::sound::voice_debrief::{DebriefSummary, VoiceDebrief};

#[test]
fn generate_script_and_estimate_duration() {
    let mut summary = DebriefSummary::new("Refactor auth system", "wt-auth");
    summary.files_changed = 4;
    summary.tests_passed = true;
    summary.highlights.push("jwt migration".to_string());
    summary.highlights.push("revocation caching".to_string());

    let script = VoiceDebrief::generate_script(&summary);
    assert!(script.contains("Refactor auth system"));
    assert!(script.contains("4 files were updated"));
    assert!(script.contains("All unit and integration tests passed cleanly"));
    assert!(script.contains("jwt migration, revocation caching"));

    let duration = VoiceDebrief::estimate_duration_seconds(&script);
    assert!(duration > 5.0 && duration < 30.0);
}

#[test]
fn generate_ssml_has_prosody_tags() {
    let summary = DebriefSummary::new("Quick patch", "wt-fix");
    let ssml = VoiceDebrief::generate_ssml(&summary);

    assert!(ssml.starts_with("<speak><prosody"));
    assert!(ssml.ends_with("</prosody></speak>"));
}
