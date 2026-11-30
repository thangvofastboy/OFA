//! A model's window by its id, the tier past it, and the free space left.
use crate::claude_session::window_size::{AUTOCOMPACT_BUFFER, Window, free, largest, window_size};

fn known(tokens: u64) -> Option<Window> {
    Some(Window {
        inferred: false,
        tokens,
    })
}

#[test]
fn current_models_have_a_1m_window_and_haiku_4_5_has_200k() {
    for model in [
        "claude-fable-5-2",
        "claude-opus-5-5",
        "claude-opus-5",
        "claude-sonnet-5-5",
        "claude-haiku-5-5",
        "claude-opus-4-8",
        "claude-sonnet-4-6",
    ] {
        assert_eq!(window_size(model, 1_000), known(1_000_000), "{model}");
    }
    assert_eq!(window_size("claude-haiku-4-5", 1_000), known(200_000));
}

#[test]
fn an_id_matches_its_own_entry_with_a_date_or_provider_prefix() {
    assert_eq!(
        window_size("claude-haiku-4-5-20251001", 1_000),
        known(200_000)
    );
    assert_eq!(
        window_size("us.anthropic.claude-haiku-4-5", 1_000),
        known(200_000)
    );
    assert_eq!(
        window_size("claude-haiku-4-5@20251001", 1_000),
        known(200_000)
    );
    // A longer number is not this model: `5-55` is not Opus 5.5.
    assert_eq!(window_size("claude-opus-5-55", 1_000), known(1_000_000));
    assert_eq!(window_size("claude-haiku-4-55", 1_000), None);
}

#[test]
fn a_model_the_table_does_not_know_has_no_window() {
    for model in [
        "claude-opus-4-5",
        "claude-sonnet-4-5",
        "gpt-5",
        "",
        "claude-",
    ] {
        assert_eq!(window_size(model, 1_000), None, "{model:?}");
    }
    assert_eq!(window_size("claude-opus-4-5[1m]", 1_000), known(1_000_000));
}

#[test]
fn usage_past_the_default_infers_the_next_tier() {
    assert_eq!(
        window_size("claude-haiku-4-5", 250_000),
        Some(Window {
            inferred: true,
            tokens: 1_000_000
        })
    );
    // Past every tier the window is at least what was used.
    assert_eq!(
        window_size("claude-opus-5-5", 1_200_000),
        Some(Window {
            inferred: true,
            tokens: 1_200_000
        })
    );
}

#[test]
fn the_largest_window_is_kept_and_a_known_one_wins_a_tie() {
    let inferred = Window {
        inferred: true,
        tokens: 1_000_000,
    };
    let haiku = "claude-haiku-4-5";
    assert_eq!(
        largest(Some((haiku, inferred)), haiku, known(200_000)),
        Some(inferred)
    );
    assert_eq!(
        largest(
            Some((haiku, known(200_000).unwrap())),
            haiku,
            Some(inferred)
        ),
        Some(inferred)
    );
    assert_eq!(
        largest(Some((haiku, inferred)), haiku, known(1_000_000)),
        known(1_000_000)
    );
    assert_eq!(largest(None, haiku, known(200_000)), known(200_000));
    assert_eq!(largest(None, haiku, None), None);
}

#[test]
fn a_model_change_starts_from_the_new_models_window() {
    let opus = known(1_000_000).unwrap();
    // Opus 5.5 at 1M, then the session switches to Haiku 4.5.
    assert_eq!(
        largest(
            Some(("claude-opus-5-5", opus)),
            "claude-haiku-4-5",
            known(200_000)
        ),
        known(200_000)
    );
    // A model with no window borrows none from the one before.
    assert_eq!(
        largest(Some(("claude-opus-5-5", opus)), "someone-elses-model", None),
        None
    );
    assert_eq!(
        largest(Some(("claude-opus-5-5", opus)), "claude-opus-5-5", None),
        None
    );
}

#[test]
fn free_space_sets_the_buffer_aside_and_never_goes_negative() {
    let window = Window {
        inferred: false,
        tokens: 1_000_000,
    };
    assert_eq!(
        free(window, 136_500),
        1_000_000 - 136_500 - AUTOCOMPACT_BUFFER
    );
    assert_eq!(free(window, 990_000), 0);
    assert_eq!(free(window, u64::MAX), 0);
}
