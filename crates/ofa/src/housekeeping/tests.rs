use super::*;
use crate::housekeeping::run::{Phase, Start};

mod run;

/// What a run of this machine started by `trigger` claims with.
fn start(trigger: Option<Trigger>) -> Start {
    Start {
        host: None,
        kind: JobKind::Files,
        phase: Phase::Scanning,
        trigger,
        window: gpui::WindowId::from(7),
        window_title: "OFA".into(),
    }
}
