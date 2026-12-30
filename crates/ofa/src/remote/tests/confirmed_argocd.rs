//! An Argo CD confirm pins what a sync or rollback changes (the synced
//! revision and newest deployment) and the server, and a rollback runs to
//! the exact deployment its ticket named.
use crate::{
    argocd::{AppState, Deployed, Server},
    remote::confirmed::{Unconfirmable, k8s},
};

fn state(synced: &str, ids: &[u64]) -> AppState {
    AppState {
        history: ids
            .iter()
            .map(|id| Deployed {
                id: *id,
                revision: format!("rev{id}"),
            })
            .collect(),
        synced: synced.to_owned(),
    }
}

#[test]
fn a_sync_or_a_new_deployment_is_drift() {
    let before = k8s::pin(&state("rev2", &[1, 2]), "argo (context prod)".into());
    assert_eq!(before.latest, Some(2));
    assert_eq!(
        k8s::verify_pin(
            &before,
            &k8s::pin(&state("rev2", &[1, 2]), "argo (context prod)".into())
        ),
        Ok(())
    );
    for after in [
        k8s::pin(&state("rev3", &[1, 2]), "argo (context prod)".into()),
        k8s::pin(&state("rev2", &[1, 2, 3]), "argo (context prod)".into()),
        k8s::pin(&state("rev2", &[1, 2]), "argo (context staging)".into()),
    ] {
        assert_eq!(
            k8s::verify_pin(&before, &after),
            Err(Unconfirmable::Changed)
        );
    }
}

#[test]
fn a_rollback_names_its_deployment_when_the_ticket_is_made() {
    let now = state("rev7", &[5, 7, 6]);
    assert_eq!(k8s::rollback_to(&now, None).map(|to| to.id), Ok(6));
    assert_eq!(k8s::rollback_to(&now, Some(5)).map(|to| to.id), Ok(5));
    assert_eq!(
        k8s::rollback_to(&now, Some(9)),
        Err(Unconfirmable::MissingResource)
    );
    assert_eq!(
        k8s::rollback_to(&state("rev1", &[1]), None),
        Err(Unconfirmable::MissingResource)
    );
    assert_eq!(
        k8s::rollback_to(&AppState::default(), None),
        Err(Unconfirmable::MissingResource)
    );
}

#[test]
fn the_confirm_names_the_server_the_cli_talks_to() {
    let context = || {
        Some(Server {
            name: "prod".into(),
            server: "argo.example:443".into(),
        })
    };
    assert_eq!(
        k8s::server_label(None, context()).as_deref(),
        Some("argo.example:443 (context prod)")
    );
    assert_eq!(
        k8s::server_label(Some("argo.other"), context()).as_deref(),
        Some("argo.other (ARGOCD_SERVER)")
    );
    assert_eq!(
        k8s::server_label(Some(" "), context()).as_deref(),
        Some("argo.example:443 (context prod)")
    );
    assert_eq!(k8s::server_label(None, None), None);
}
