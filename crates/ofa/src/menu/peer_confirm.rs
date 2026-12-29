//! Confirms on this computer what `ofa remote peer run` asked another
//! computer to do, when that computer wants a confirm. Its window dialog is
//! the only way to confirm: never a flag, a file or the control socket. The
//! other computer's text is data, shown bounded and without controls, under
//! the name this computer paired it as. Yes is click-only, since a command
//! line, not the user, opened it.
use super::Page;
use crate::{
    HerdrWindow,
    i18n::{tr, trf},
    remote::peer::{run, store::Peer},
    window::Flash,
};
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

/// A little under the other computer's 60 seconds, for the round trip.
const ANSWER_WITHIN: Duration = Duration::from_secs(50);

/// What the other computer asked to confirm, and how to answer it.
pub(crate) struct PeerConfirm {
    asked: run::Asked,
    at: Instant,
    peer: Peer,
    words: Vec<String>,
}

impl HerdrWindow {
    /// Shows the question, unless another page holds the window.
    pub(crate) fn ask_peer_confirm(
        &mut self,
        peer: Peer,
        words: Vec<String>,
        asked: run::Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.menu.page.is_some() || !self.open_menu(window, cx) {
            return false;
        }
        self.menu.peer_confirm = Some(PeerConfirm {
            asked,
            at: Instant::now(),
            peer,
            words,
        });
        self.menu.page = Some(Page::PeerConfirm);
        window.activate_window();
        true
    }

    /// Sends the ticket back, then says how it went.
    fn confirm_peer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = self.menu.peer_confirm.take();
        self.dismiss_menu(window, cx);
        let Some(PeerConfirm {
            asked,
            at,
            peer,
            words,
        }) = asked
        else {
            return;
        };
        if at.elapsed() > ANSWER_WITHIN {
            let text = trf(
                "The confirm for {} expired; nothing ran. Run the command again.",
                &[&peer.name],
            );
            self.show_flash(Flash::warning(text), cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            let ran = run::send(&peer, &words, Some(asked.ticket), cx).await;
            let flash = match ran {
                Ok(answered) if (200..300).contains(&answered.status) => {
                    Flash::success(trf("Done on {}: {}", &[&peer.name, &asked.text]))
                }
                Ok(answered) => {
                    let field = |name: &str| {
                        answered
                            .body
                            .get(name)
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("")
                            .chars()
                            .filter(|character| !character.is_control())
                            .take(run::MAX_TEXT)
                            .collect::<String>()
                    };
                    let text = match field("error").as_str() {
                        "target_changed" => trf(
                            "{} changed since you were asked; nothing ran. Run the command again.",
                            &[&peer.name],
                        ),
                        _ => trf("{} did not run it: {}", &[&peer.name, &field("message")]),
                    };
                    Flash::warning(text)
                }
                Err(error) => Flash::warning(format!("{}: {error}", peer.name)),
            };
            this.update(cx, |view, cx| view.show_flash(flash, cx)).ok();
        })
        .detach();
    }

    pub(in crate::menu) fn render_peer_confirm(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let Some(asked) = &self.menu.peer_confirm else {
            return div();
        };
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .p(px(8.))
                .rounded(px(crate::config::corners::control()))
                .when(primary, |button| button.bg(rgb(theme.active)))
                .when(!primary, |button| button.hover(|s| s.bg(rgb(theme.active))))
                .cursor_pointer()
                .child(label)
        };
        div()
            .debug_selector(|| "peer-confirm".into())
            .child(
                div()
                    .p(px(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(trf(
                        "Confirm on {}?",
                        &[&format!("{} ({})", asked.peer.name, asked.peer.host)],
                    )),
            )
            .child(
                div().px(px(8.)).child(
                    div()
                        .debug_selector(|| "peer-confirm-text".into())
                        .rounded(px(crate::config::corners::control()))
                        .bg(rgb(theme.active))
                        .px(px(10.))
                        .py(px(6.))
                        .child(asked.asked.text.clone()),
                ),
            )
            .child(div().p(px(8.)).text_color(rgb(theme.muted)).child(tr(
                "A command run here with `ofa remote peer run` asked for it. That computer checks it again before it acts.",
            )))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .p(px(8.))
                    .child(button("peer-confirm-yes", tr("Yes"), true).on_click(
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.confirm_peer(window, cx);
                        }),
                    ))
                    .child(button("peer-confirm-no", tr("No"), false).on_click(
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.menu.peer_confirm = None;
                            this.dismiss_menu(window, cx);
                        }),
                    )),
            )
    }
}
