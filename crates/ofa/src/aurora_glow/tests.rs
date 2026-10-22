use super::*;

#[test]
fn default_controller_is_idle() {
    let controller = AuroraGlowController::new();
    assert_eq!(controller.state, GlowState::Idle);
    let color = controller.current_glow(0.0);
    assert!(color.a < 0.25);
}

#[test]
fn thinking_state_oscillates_purple_sine_wave() {
    let mut controller = AuroraGlowController::new();
    controller.state = GlowState::Thinking {
        pulse_speed_hz: 0.5,
    };

    let color_t0 = controller.current_glow(0.0);
    let color_t1 = controller.current_glow(0.5);

    assert_eq!(color_t0.r, 0.65);
    assert_eq!(color_t0.b, 0.95);
    assert!(color_t0.a >= 0.2 && color_t0.a <= 1.0);
    assert!(color_t1.a >= 0.2 && color_t1.a <= 1.0);
}

#[test]
fn success_state_fades_emerald_alpha() {
    let mut controller = AuroraGlowController::new();
    controller.state = GlowState::Success {
        elapsed_ms: 0,
        duration_ms: 1000,
    };
    let start_color = controller.current_glow(0.0);

    controller.state = GlowState::Success {
        elapsed_ms: 1000,
        duration_ms: 1000,
    };
    let end_color = controller.current_glow(0.0);

    assert_eq!(start_color.g, 0.85);
    assert!(start_color.a > 0.5);
    assert_eq!(end_color.a, 0.0);
}

mod tracker {
    use super::*;
    use herdr_client::protocol::AgentStatus;
    use std::time::{Duration, Instant};

    fn at(tracker: &mut Tracker, status: AgentStatus, now: Instant) -> Vec<PaneGlow> {
        tracker.glows([("p1", status)], now)
    }

    #[test]
    fn working_pulses_blocked_alerts_and_idle_is_dark() {
        let mut tracker = Tracker::default();
        let now = Instant::now();
        let working = at(&mut tracker, AgentStatus::Working, now);
        assert_eq!(working.len(), 1);
        assert_eq!(working[0].color_at(now).unwrap().b, 0.95);
        let blocked = at(&mut tracker, AgentStatus::Blocked, now);
        assert_eq!(blocked[0].color_at(now).unwrap().r, 0.95);
        assert!(at(&mut tracker, AgentStatus::Idle, now).is_empty());
        assert!(at(&mut tracker, AgentStatus::Unknown, now).is_empty());
    }

    #[test]
    fn a_finished_glow_fades_out_from_when_it_began() {
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let glow = at(&mut tracker, AgentStatus::Done, start).remove(0);
        let first = glow.color_at(start).unwrap();
        let later = glow.color_at(start + Duration::from_secs(1)).unwrap();
        assert!(later.a < first.a);
        assert!(glow.color_at(start + SUCCESS_FADE).is_none());
        let gone = at(&mut tracker, AgentStatus::Done, start + SUCCESS_FADE);
        assert!(gone.is_empty());
        // A new run restarts the clock for the same pane.
        at(&mut tracker, AgentStatus::Working, start + SUCCESS_FADE);
        let again = at(&mut tracker, AgentStatus::Done, start + SUCCESS_FADE);
        assert_eq!(again.len(), 1);
    }

    #[test]
    fn a_pane_that_disappears_is_forgotten() {
        let mut tracker = Tracker::default();
        let now = Instant::now();
        at(&mut tracker, AgentStatus::Done, now);
        assert!(tracker.glows([], now).is_empty());
        assert!(tracker.seen.is_empty());
    }
}
