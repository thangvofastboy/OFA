//! A saved SSH device's "Remote PC" page: pairing this computer with the
//! OFA on that device, so this one can control it, and the pairing's state.
//! Everything that reads `peers.json` or reaches the device runs off the UI
//! thread through `remote::peer`; the page only shows where it stands.
//!
//! Before pairing, the field takes the code that computer's screen shows,
//! or "Get a code over SSH" fetches one there. Once paired, the field takes
//! that computer's terminal secret, kept in memory for this session only
//! (`remote::peer::secret`). There is no PWA tab: the GUI that drives the
//! peer is a later phase.
use super::HostMenu;
use crate::i18n::{tr, trf};
use crate::{
    HerdrWindow,
    menu::Page,
    remote::peer::{
        link::{self, Credential, Pairing},
        secret::{Secret, Secrets},
        store::{self, Listed, Peer},
    },
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use std::sync::{Arc, atomic::AtomicBool};

/// What the page knows of the pairing saved for this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Saved {
    Reading,
    None,
    Paired(Listed),
    Unreadable(String),
}

/// The last thing the page did, or is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Idle,
    Working(&'static str),
    Done(String),
    Failed(String),
}

pub(crate) struct RemotePc {
    pub(crate) saved: Saved,
    pub(crate) status: Status,
    pub(crate) input: Entity<SearchInput>,
    /// Forget was clicked once; the next click forgets the pairing.
    pub(crate) forget_armed: bool,
    /// Set when the page closes, so a pairing still running stops.
    cancel: Arc<AtomicBool>,
}

impl Drop for RemotePc {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Release);
    }
}

/// What a job off the UI thread hands back.
enum Outcome {
    Saved(Saved),
    Status(Status, Saved),
    /// A check that sent the terminal secret, and whether the peer took it.
    Checked {
        status: Status,
        saved: Saved,
        target: String,
        secret_taken: bool,
    },
}

/// The pairing saved for `target`, read from `peers.json`. Blocks.
fn read(target: &str) -> Saved {
    let Some(dir) = crate::preferences::state_dir() else {
        return Saved::None;
    };
    match store::load(&dir) {
        Ok(peers) => peers
            .iter()
            .find(|peer| peer.host == target)
            .map_or(Saved::None, |peer| Saved::Paired(Listed::from(peer))),
        Err(error) => Saved::Unreadable(error.to_string()),
    }
}

/// The peer saved for `target`, with its token. Blocks.
fn load_peer(target: &str) -> Result<Peer, crate::remote::peer::Error> {
    let dir = crate::preferences::state_dir().ok_or(crate::remote::peer::Error::Unsupported)?;
    store::load(&dir)?
        .into_iter()
        .find(|peer| peer.host == target)
        .ok_or(crate::remote::peer::Error::NotPaired)
}

/// What this computer is called on the peer's list. Blocks.
fn this_computer() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && name.len() <= 64)
        .unwrap_or_else(|| "OFA".to_owned())
}

/// Pairs with the peer behind `target` and saves it as `label`. Blocks.
fn pair(target: &str, label: &str, code: Option<&str>, cancel: &AtomicBool) -> Outcome {
    let result = (|| {
        let dir = crate::preferences::state_dir().ok_or(crate::remote::peer::Error::Unsupported)?;
        let name = this_computer();
        let pairing = Pairing {
            host: target,
            code,
            name: &name,
            unix: chrono::Utc::now().timestamp(),
        };
        let mut peer = link::pair(&pairing, cancel)?;
        peer.name = label.to_owned();
        let mut peers = store::load(&dir)?;
        store::upsert(&mut peers, peer)?;
        store::save(&dir, &peers)
    })();
    let status = match result {
        Ok(()) => Status::Done(
            tr("Paired. Approve this computer in Settings on that computer.").to_owned(),
        ),
        Err(error) => Status::Failed(error.to_string()),
    };
    Outcome::Status(status, read(target))
}

/// Reaches the paired peer and asks it something only an approved device
/// may, so the page can say whether it was approved. Blocks.
fn check(target: &str, secret: Option<Secret>, cancel: &AtomicBool) -> Outcome {
    let sent = secret.is_some();
    let result = load_peer(target).and_then(|peer| {
        let session = link::connect(&peer, cancel)?;
        session.client.send(
            "/api/health",
            None,
            Credential::Token {
                token: &peer.token,
                secret: secret.as_ref(),
            },
        )
    });
    let secret_taken = !matches!(result, Err(crate::remote::peer::Error::SecretRefused));
    let status = match result {
        Ok(_) => Status::Done(tr("Approved and reachable.").to_owned()),
        Err(crate::remote::peer::Error::NeedsApproval) => {
            Status::Done(tr("Waiting for approval in Settings on that computer.").to_owned())
        }
        Err(error) => Status::Failed(error.to_string()),
    };
    if !sent {
        return Outcome::Status(status, read(target));
    }
    Outcome::Checked {
        status,
        saved: read(target),
        target: target.to_owned(),
        secret_taken,
    }
}

/// Forgets the pairing saved for `target` on this computer. Blocks.
fn forget(target: &str) -> Outcome {
    let result = (|| {
        let dir = crate::preferences::state_dir().ok_or(crate::remote::peer::Error::Unsupported)?;
        let mut peers = store::load(&dir)?;
        if store::forget(&mut peers, target) {
            store::save(&dir, &peers)?;
        }
        Ok::<_, crate::remote::peer::Error>(())
    })();
    let status = match result {
        Ok(()) => Status::Done(tr("Forgotten on this computer. Remove it there too.").to_owned()),
        Err(error) => Status::Failed(error.to_string()),
    };
    Outcome::Status(status, read(target))
}

impl HerdrWindow {
    /// Opens the page and reads the saved pairing off the UI thread.
    pub(super) fn open_remote_pc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.menu.host.as_ref().and_then(HostMenu::ssh_target) else {
            return;
        };
        let target = target.to_owned();
        let input = cx.new(SearchInput::new);
        input.update(cx, |input, cx| {
            input.set_appearance(self.config.ui.clone(), self.theme.clone(), cx);
            input.set_placeholder("123456", cx);
            window.focus(&input.focus, cx);
        });
        if let Some(host) = &mut self.menu.host {
            host.remote_pc = Some(RemotePc {
                saved: Saved::Reading,
                status: Status::Idle,
                input,
                forget_armed: false,
                cancel: Arc::default(),
            });
        }
        self.menu.page = Some(Page::RemotePc);
        self.run_remote_pc(None, move |_| Outcome::Saved(read(&target)), cx);
    }

    /// Runs `job` off the UI thread and shows what it hands back, unless
    /// the page closed meanwhile.
    fn run_remote_pc(
        &mut self,
        working: Option<&'static str>,
        job: impl FnOnce(&AtomicBool) -> Outcome + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self
            .menu
            .host
            .as_mut()
            .and_then(|host| host.remote_pc.as_mut())
        else {
            return;
        };
        if matches!(page.status, Status::Working(_)) {
            return;
        }
        page.forget_armed = false;
        if let Some(working) = working {
            page.status = Status::Working(working);
        }
        let cancel = page.cancel.clone();
        let background = cx.background_executor().spawn(async move { job(&cancel) });
        cx.spawn(async move |this, cx| {
            let outcome = background.await;
            let _ = this.update(cx, |this, cx| {
                let Some(page) = this
                    .menu
                    .host
                    .as_mut()
                    .and_then(|host| host.remote_pc.as_mut())
                else {
                    return;
                };
                match outcome {
                    Outcome::Saved(saved) => page.saved = saved,
                    Outcome::Status(status, saved) => {
                        page.status = status;
                        page.saved = saved;
                    }
                    Outcome::Checked {
                        status,
                        saved,
                        target,
                        secret_taken,
                    } => {
                        page.status = status;
                        page.saved = saved;
                        let secrets = cx.default_global::<Secrets>();
                        if secret_taken {
                            secrets.accepted(&target);
                        } else if secrets.refused(&target) {
                            page.status = Status::Failed(
                                tr("That computer refused its terminal secret three times; type it again.")
                                    .to_owned(),
                            );
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Enter in the field: pairs with the code typed, or, once paired,
    /// keeps the terminal secret typed for this session.
    pub(super) fn submit_remote_pc(&mut self, cx: &mut Context<Self>) {
        let Some(host) = &self.menu.host else {
            return;
        };
        let Some(page) = &host.remote_pc else {
            return;
        };
        if page.input.read(cx).is_composing() {
            return;
        }
        let text = page.input.read(cx).text().trim().to_owned();
        let target = host.target.clone();
        match page.saved {
            Saved::Paired(_) => self.keep_peer_secret(&target, &text, cx),
            Saved::None => {
                let code = text
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect::<String>();
                if code.len() != 6 {
                    self.remote_pc_status(
                        Status::Failed(tr("Type the six digits that computer shows.").to_owned()),
                        cx,
                    );
                    return;
                }
                self.pair_remote_pc(Some(code), cx);
            }
            Saved::Reading | Saved::Unreadable(_) => {}
        }
    }

    /// Pairs with `code`, or with one fetched over SSH when there is none.
    fn pair_remote_pc(&mut self, code: Option<String>, cx: &mut Context<Self>) {
        let Some(host) = &self.menu.host else {
            return;
        };
        let (target, label) = (host.target.clone(), host.label.clone());
        self.run_remote_pc(
            Some(tr("Pairing…")),
            move |cancel| pair(&target, &label, code.as_deref(), cancel),
            cx,
        );
    }

    fn check_remote_pc(&mut self, cx: &mut Context<Self>) {
        let Some(host) = &self.menu.host else {
            return;
        };
        let target = host.target.clone();
        let secret = cx
            .try_global::<Secrets>()
            .and_then(|secrets| secrets.get(&target).cloned());
        self.run_remote_pc(
            Some(tr("Checking…")),
            move |cancel| check(&target, secret, cancel),
            cx,
        );
    }

    /// The first click only arms Forget; the second forgets the pairing.
    fn forget_remote_pc(&mut self, cx: &mut Context<Self>) {
        let Some(host) = &mut self.menu.host else {
            return;
        };
        let Some(page) = &mut host.remote_pc else {
            return;
        };
        if !page.forget_armed {
            page.forget_armed = true;
            cx.notify();
            return;
        }
        let target = host.target.clone();
        cx.default_global::<Secrets>().forget(&target);
        self.run_remote_pc(Some(tr("Forgetting…")), move |_| forget(&target), cx);
    }

    /// Keeps `text` as the peer's terminal secret for this session, in
    /// memory only, and clears the field.
    fn keep_peer_secret(&mut self, target: &str, text: &str, cx: &mut Context<Self>) {
        let Some(secret) = Secret::parse(text) else {
            self.remote_pc_status(
                Status::Failed(tr("That is not a terminal secret.").to_owned()),
                cx,
            );
            return;
        };
        cx.default_global::<Secrets>().set(target, secret);
        if let Some(page) = self
            .menu
            .host
            .as_mut()
            .and_then(|host| host.remote_pc.as_mut())
        {
            page.input
                .update(cx, |input, cx| input.set_text_selected("", cx));
        }
        self.remote_pc_status(
            Status::Done(tr("Terminal secret kept until OFA quits.").to_owned()),
            cx,
        );
    }

    fn remote_pc_status(&mut self, status: Status, cx: &mut Context<Self>) {
        if let Some(page) = self
            .menu
            .host
            .as_mut()
            .and_then(|host| host.remote_pc.as_mut())
        {
            page.status = status;
            cx.notify();
        }
    }

    pub(super) fn render_remote_pc(&self, host: &HostMenu, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let small = px(self.config.ui.size * 0.85);
        let mut body = div()
            .debug_selector(|| "remote-pc".into())
            .w(px(360.))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .truncate()
                    .child(trf("Remote PC: {}", &[&host.label])),
            );
        let Some(page) = &host.remote_pc else {
            return body;
        };
        let state = match &page.saved {
            Saved::Reading => tr("Reading…").to_owned(),
            Saved::None => tr("Not paired. Turn on the peer link in OFA's Settings on that computer, then type the code it shows, or get one over SSH.").to_owned(),
            Saved::Paired(peer) => trf("Paired as {} on {}.", &[&peer.name, &store::paired_date(peer.paired)]),
            Saved::Unreadable(error) => error.clone(),
        };
        body = body.child(
            div()
                .debug_selector(|| "remote-pc-state".into())
                .text_size(small)
                .text_color(rgb(theme.muted))
                .child(state),
        );
        let paired = matches!(page.saved, Saved::Paired(_));
        let label = if paired {
            tr("Terminal secret for typing there (kept until OFA quits)")
        } else {
            tr("Pairing code")
        };
        body = body.child(div().text_size(small).child(label)).child(
            div()
                .debug_selector(|| "remote-pc-input".into())
                .px(px(6.))
                .py(px(4.))
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .child(page.input.clone()),
        );
        let button = |id: &'static str, label: &str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px(px(8.))
                .py(px(4.))
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .cursor_pointer()
                .hover(|button| button.bg(rgb(theme.active)))
                .child(label.to_owned())
        };
        let mut buttons = div().flex().flex_wrap().gap(px(6.));
        if paired {
            buttons = buttons
                .child(button("remote-pc-open", tr("Open")).on_click(cx.listener(
                    |this, _, window, cx| {
                        let target = this
                            .menu
                            .host
                            .as_ref()
                            .and_then(HostMenu::ssh_target)
                            .map(str::to_owned);
                        if let Some(target) = target {
                            this.dismiss_menu(window, cx);
                            this.open_peer_drawer(Some(target), window, cx);
                        }
                    },
                )))
                .child(
                    button("remote-pc-check", tr("Check"))
                        .on_click(cx.listener(|this, _, _, cx| this.check_remote_pc(cx))),
                )
                .child(
                    button(
                        "remote-pc-forget",
                        if page.forget_armed {
                            tr("Click again to forget")
                        } else {
                            tr("Forget")
                        },
                    )
                    .text_color(crate::menu::danger(theme))
                    .on_click(cx.listener(|this, _, _, cx| this.forget_remote_pc(cx))),
                );
        } else if page.saved == Saved::None {
            buttons = buttons
                .child(
                    button("remote-pc-pair", tr("Pair"))
                        .on_click(cx.listener(|this, _, _, cx| this.submit_remote_pc(cx))),
                )
                .child(
                    button("remote-pc-ssh-code", tr("Get a code over SSH"))
                        .on_click(cx.listener(|this, _, _, cx| this.pair_remote_pc(None, cx))),
                );
        }
        body = body.child(buttons);
        let (text, failed) = match &page.status {
            Status::Idle => return body,
            Status::Working(text) => ((*text).to_owned(), false),
            Status::Done(text) => (text.clone(), false),
            Status::Failed(text) => (text.clone(), true),
        };
        body.child(
            div()
                .debug_selector(|| "remote-pc-status".into())
                .text_size(small)
                .when(failed, |row| row.text_color(crate::menu::danger(theme)))
                .child(text),
        )
    }
}
