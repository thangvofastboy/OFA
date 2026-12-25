use crate::remote::tailscale_line::{Action, Platform, line};
use crate::tailscale::State;

fn every_state() -> Vec<State> {
    vec![
        State::NotInstalled,
        State::NotRunning,
        State::Unknown,
        State::Off,
        State::SignedOut { sign_in: None },
        State::SignedOut {
            sign_in: Some("https://login.tailscale.com/a/x".into()),
        },
        State::AwaitingApproval,
        State::Starting,
        State::Running,
    ]
}

#[test]
fn a_failed_probe_never_contradicts_a_found_address() {
    for state in [State::NotInstalled, State::NotRunning, State::Unknown] {
        let found = line(&state, true, Platform::Linux);
        assert_eq!(found.text, "Tailscale is on.", "{state:?}");
        assert!(found.actions.is_empty(), "{state:?}");
        assert_ne!(
            line(&state, false, Platform::Linux).text,
            "Tailscale is on."
        );
    }
}

#[test]
fn a_definite_state_shows_with_or_without_an_address() {
    for state in [
        State::Off,
        State::SignedOut { sign_in: None },
        State::AwaitingApproval,
        State::Starting,
    ] {
        assert_eq!(
            line(&state, true, Platform::Linux),
            line(&state, false, Platform::Linux),
            "{state:?}"
        );
        assert_ne!(line(&state, true, Platform::Linux).text, "Tailscale is on.");
    }
}

#[test]
fn running_without_an_interface_says_a_phone_cannot_reach_it() {
    assert_eq!(
        line(&State::Running, true, Platform::Linux).text,
        "Tailscale is on."
    );
    let without = line(&State::Running, false, Platform::Linux);
    assert!(without.text.contains("no Tailscale network interface"));
}

#[test]
fn linux_copies_a_command_and_other_systems_point_at_the_app() {
    let copy = |state: &State| {
        line(state, false, Platform::Linux)
            .actions
            .into_iter()
            .find_map(|action| match action {
                Action::Copy { command } => Some(command),
                Action::Open { .. } => None,
            })
    };
    assert_eq!(
        copy(&State::NotRunning),
        Some("sudo systemctl enable --now tailscaled")
    );
    assert_eq!(copy(&State::Off), Some("sudo tailscale up"));
    assert_eq!(
        copy(&State::SignedOut { sign_in: None }),
        Some("sudo tailscale up")
    );
    for state in every_state() {
        let other = line(&state, false, Platform::Other);
        assert!(
            !other
                .actions
                .iter()
                .any(|action| matches!(action, Action::Copy { .. })),
            "{state:?}"
        );
    }
    assert!(line(&State::Off, false, Platform::Other).hint.is_some());
}

#[test]
fn pages_open_only_for_their_states() {
    let urls = |state: &State| -> Vec<String> {
        line(state, false, Platform::Linux)
            .actions
            .into_iter()
            .filter_map(|action| match action {
                Action::Open { url, .. } => Some(url),
                Action::Copy { .. } => None,
            })
            .collect()
    };
    assert_eq!(
        urls(&State::NotInstalled),
        ["https://tailscale.com/download"]
    );
    assert_eq!(
        urls(&State::AwaitingApproval),
        ["https://login.tailscale.com/admin/machines"]
    );
    assert_eq!(
        urls(&State::SignedOut {
            sign_in: Some("https://login.tailscale.com/a/x".into())
        }),
        ["https://login.tailscale.com/a/x"]
    );
    for state in [
        State::Off,
        State::Starting,
        State::Unknown,
        State::NotRunning,
    ] {
        assert!(urls(&state).is_empty(), "{state:?}");
    }
}

#[test]
fn every_text_has_a_vietnamese_translation() {
    for state in every_state() {
        for address_found in [false, true] {
            for platform in [Platform::Linux, Platform::Other] {
                let shown = line(&state, address_found, platform);
                let mut texts = vec![shown.text];
                texts.extend(shown.hint);
                texts.extend(shown.actions.iter().filter_map(|action| match action {
                    Action::Open { label, .. } => Some(*label),
                    Action::Copy { .. } => None,
                }));
                for text in texts {
                    assert_ne!(
                        crate::i18n::vietnamese_of(text),
                        text,
                        "untranslated: {text}"
                    );
                }
            }
        }
    }
}
