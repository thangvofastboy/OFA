use crate::sound::chimes::*;
use core::prelude::v1::test;

#[test]
fn audio_cue_descriptions_and_defaults() {
    let pass = AudioCue::BuildSuccess;
    assert!(pass.default_enabled());
    assert!(pass.description().contains("completion chime"));

    let click = AudioCue::KeyClick;
    assert!(!click.default_enabled()); // Opt-in
    assert!(click.description().contains("Mechanical keyboard"));
}
