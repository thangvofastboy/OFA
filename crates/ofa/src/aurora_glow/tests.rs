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
    controller.set_thinking();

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
