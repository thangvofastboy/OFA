//! Words the Remote PC drawer shows for typed peer errors and raw wire
//! values. The error types stay typed; they become translated text only here,
//! at the display boundary.
use crate::{
    i18n::{tr, trf},
    remote::peer::{self, link::Unready, source},
};

/// A translated, bounded message for a failed peer request.
pub(super) fn error_text(error: &peer::Error) -> String {
    use peer::Error as E;
    let text = match error {
        E::Ambiguous { name } => trf(
            "Several paired computers are called {}; name the SSH device instead",
            &[name],
        ),
        E::BadPairing => {
            tr("The other computer answered the pairing with something OFA does not read")
                .to_owned()
        }
        E::BadProof => tr("The other computer did not prove it is the OFA paired here").to_owned(),
        E::BadStatus(_) => {
            tr("The other computer's status over SSH is not one OFA reads").to_owned()
        }
        E::Cancelled => tr("Cancelled").to_owned(),
        E::Forward(_) => tr("The forward to the other computer failed").to_owned(),
        E::ForwardTimedOut => {
            tr("The forward to the other computer did not start listening in time").to_owned()
        }
        E::KeyChanged => tr(
            "The other computer's peer key changed since it was paired; forget it and pair again",
        )
        .to_owned(),
        E::Locked => tr("Too many failed attempts on the other computer; wait a minute").to_owned(),
        E::NeedsApproval => tr(
            "The other computer has not approved this one yet; approve it in OFA's Settings there",
        )
        .to_owned(),
        E::NotPaired => tr("This computer is not paired with that one").to_owned(),
        E::NotReady(unready) => trf(
            "The other computer cannot be paired with now: {}",
            &[&unready_text(*unready)],
        ),
        E::PeerRunSize { bytes, words } => trf(
            "Send 1 to {} words, at most {} bytes in all",
            &[words, bytes],
        ),
        E::PeersFileUnsafe { path } => trf(
            "{} is not a regular file owned by you with mode 0600; OFA will not read it",
            &[&path.display()],
        ),
        E::PeersRead { path, .. } => trf("Cannot read {}", &[&path.display()]),
        E::PeersShape { path, .. } => trf("{} is damaged", &[&path.display()]),
        E::PeersSize { path } => trf("{} is larger than OFA reads", &[&path.display()]),
        E::PeersWrite { path, .. } => trf("Cannot save {}", &[&path.display()]),
        E::Refused { status } => trf("The other computer refused the request ({})", &[status]),
        E::SecretRefused => {
            tr("The other computer wants its terminal secret key for this").to_owned()
        }
        E::Ssh(_) => tr("Running OFA on the other computer over SSH failed").to_owned(),
        E::TooMany { limit } => trf("At most {} computers can be paired here", &[limit]),
        E::Unauthorized => {
            tr("The other computer did not accept this computer's token or code").to_owned()
        }
        E::Unreachable(_) => {
            tr("The other computer could not be reached through the forward").to_owned()
        }
        E::Unsupported => {
            tr("The peer link reaches its peer through SSH, which this system cannot do here")
                .to_owned()
        }
    };
    source::sanitize_text(&text, source::MAX_LABEL)
}

fn unready_text(unready: Unready) -> &'static str {
    match unready {
        Unready::LinkOff => {
            tr("its peer link is off; turn it on in OFA's Settings on that computer")
        }
        Unready::NoKey => tr("its peer link has no identity yet"),
        Unready::NotRunning => tr("OFA is not running there"),
        Unready::PortFailed => tr("its peer listener could not open its port"),
        Unready::PortMismatch => tr("its peer listener serves another port than its settings say"),
        Unready::Unconfirmed => {
            tr("its peer link waits for its confirmation in Settings on that computer")
        }
    }
}

/// The words for a peer's `phone_cleanup` setting; an unknown value shows as
/// sent, already sanitized when parsed.
pub(super) fn phone_cleanup_label(value: &str) -> &str {
    match value {
        "off" => tr("Off"),
        "ask" => tr("Ask the computer"),
        "confirm_on_phone" => tr("Confirm on phone"),
        other => other,
    }
}

/// The words for a task state as the computer's own task view shows them.
pub(super) fn task_state_label(state: &str) -> &str {
    match state.parse::<crate::ledger::TaskState>() {
        Ok(state) => tr(crate::orchestrator::task_state_label(state)),
        Err(_) => state,
    }
}

/// What the peer's Clean up drawer is doing, when it says.
pub(super) fn cleanup_state_label(state: &str) -> Option<&'static str> {
    match state {
        "starting" => Some(tr("Starting a scan…")),
        "scanning" => Some(tr("Scanning…")),
        "removing" => Some(tr("Removing…")),
        "report" => Some(tr("Scan finished")),
        "failed" => Some(tr("The last scan failed")),
        "closed" => Some(tr("Not scanned yet")),
        _ => None,
    }
}
