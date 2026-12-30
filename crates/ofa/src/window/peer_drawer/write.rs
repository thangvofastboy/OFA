//! Confirmed writes on a peer. A write runs apart from the drawer's fetches:
//! a refresh, a section switch or a closed drawer never drops its result, and
//! the drawer keeps its other actions waiting until it ends.
use super::{ConfirmKind, PeerDrawer, RunningWrite, WriteOutcome, error_text};
use crate::{
    HerdrWindow,
    i18n::{tr, trf},
    remote::peer::{
        self,
        secret::{Secret, Secrets},
        source,
    },
};
use gpui::Context;
use std::sync::atomic::AtomicBool;

/// Where the person types a peer's terminal secret.
pub(super) fn missing_secret_text() -> &'static str {
    tr(
        "Type this computer's terminal secret in its device menu under Remote PC… before running confirmed actions.",
    )
}

/// The terminal secret kept for `host` this session, if any.
pub(super) fn peer_secret<T>(host: &str, cx: &Context<T>) -> Option<Secret> {
    cx.try_global::<Secrets>()
        .and_then(|secrets| secrets.get(host))
        .cloned()
}

impl HerdrWindow {
    /// Runs a confirmed peer write off the UI thread, updating `Secrets`
    /// acceptance/refusal counters, keeping its outcome shown, and refreshing
    /// the active section on success.
    fn run_peer_write<F>(&mut self, host: String, title: String, cx: &mut Context<Self>, op: F)
    where
        F: FnOnce(
                &peer::link::Client,
                &peer::store::Token,
                &AtomicBool,
            ) -> peer::Result<serde_json::Value>
            + Send
            + 'static,
    {
        let Some(drawer) = &mut self.peer_drawer else {
            return;
        };
        if drawer.writing() {
            return;
        }
        let Some(peer) = drawer.peers.iter().find(|p| p.host == host).cloned() else {
            return;
        };
        drawer.write = Some(RunningWrite {
            host: host.clone(),
            title: title.clone(),
        });
        drawer.write_outcome = None;
        let executor = cx.background_executor().clone();
        // Detached: closing the drawer must not stop the secret's accounting,
        // and a drawer open when it ends still shows how it went.
        cx.spawn(async move |this, cx| {
            let outcome = executor
                .spawn(async move {
                    let cancel = AtomicBool::new(false);
                    source::with_peer(&peer, &cancel, |client, token| op(client, token, &cancel))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let shown = match outcome {
                    Ok(_) => {
                        cx.default_global::<Secrets>().accepted(&host);
                        WriteOutcome::Done(trf("Done on {}: {}", &[&host, &title]))
                    }
                    Err(peer::Error::SecretRefused) => {
                        let dropped = cx.default_global::<Secrets>().refused(&host);
                        WriteOutcome::Failed(if dropped {
                            tr("That computer refused its terminal secret three times; type it again.")
                                .to_owned()
                        } else {
                            error_text(&peer::Error::SecretRefused)
                        })
                    }
                    Err(error) => WriteOutcome::Failed(trf(
                        "Failed on {}: {}",
                        &[&host, &error_text(&error)],
                    )),
                };
                let refresh = matches!(shown, WriteOutcome::Done(_));
                let Some(drawer) = &mut this.peer_drawer else {
                    return;
                };
                drawer.write = None;
                drawer.write_outcome = Some(shown);
                if refresh && drawer.selected_host.as_deref() == Some(host.as_str()) {
                    this.refresh_peer_drawer(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn confirm_peer_action(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = self.peer_drawer.as_mut() else {
            return;
        };
        if drawer.writing() {
            return;
        }
        let Some(confirm) = drawer.take_confirm() else {
            return;
        };
        let (host, title) = (confirm.host, confirm.title);
        if let ConfirmKind::PrMerge { head_oid, method } = confirm.action {
            // The merge route takes the pairing token alone.
            self.run_peer_write(host, title, cx, move |client, token, cancel| {
                source::pr_merge(client, token, &head_oid, &method, cancel)
            });
            return;
        }
        let Some(secret) = peer_secret(&host, cx) else {
            if let Some(drawer) = &mut self.peer_drawer {
                drawer.write_outcome = Some(WriteOutcome::Failed(missing_secret_text().to_owned()));
            }
            cx.notify();
            return;
        };
        match confirm.action {
            ConfirmKind::TaskAction(action) => {
                self.run_peer_write(host, title, cx, move |client, token, cancel| {
                    source::send_task_action(client, token, &secret, &action, cancel)
                });
            }
            ConfirmKind::CleanupRemove { ids, scan } => {
                self.run_peer_write(host, title, cx, move |client, token, cancel| {
                    source::cleanup_remove(client, token, &secret, &scan, &ids, cancel)
                });
            }
            ConfirmKind::ClaudeSend { confirmed, token } => {
                self.run_peer_write(host, title, cx, move |client, peer_token, cancel| {
                    source::claude_command_send(
                        client, peer_token, &secret, &token, confirmed, cancel,
                    )
                });
            }
            ConfirmKind::PrMerge { .. } => {}
        }
    }
}

impl PeerDrawer {
    /// The line shown while a write runs, naming the peer and the action.
    pub(super) fn write_text(&self) -> Option<String> {
        let write = self.write.as_ref()?;
        Some(trf("Running on {}: {}…", &[&write.host, &write.title]))
    }
}
