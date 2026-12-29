//! `remote peer run`: finds the paired computer, then reaches it and runs
//! the words there on the background executor. The peer's terminal secret,
//! held in this app's memory, is copied for the job and its refusals counted.
use super::super::socket;
use crate::{
    control::{
        Via,
        protocol::{Caller, ErrorCode, Response, settings::Reply},
    },
    remote::peer::{Error, link::Answered, run, store::Peer},
};
use gpui::App;

/// The largest peer answer passed on: the socket's message limit less room
/// for the envelope.
const MAX_ANSWER: usize = 200 * 1024;

pub(super) fn serve(
    caller: &Caller,
    name: String,
    words: Vec<String>,
    incoming: socket::Incoming,
    cx: &mut App,
) {
    // A paired device's command never reaches on to a third computer.
    if let Some(Via::Remote { .. }) = caller.via {
        return incoming.respond(Response::error(
            ErrorCode::Unsupported,
            "A command relayed from a paired device does not reach another computer",
        ));
    }
    if let Err(error) = run::check(&words) {
        return incoming.respond(refusal(&error));
    }
    let Some(dir) = crate::preferences::state_dir() else {
        return incoming.respond(refusal(&Error::Unsupported));
    };
    let loaded = cx
        .background_executor()
        .spawn(async move { run::load(&dir, &name) });
    cx.spawn(async move |cx| {
        let peer = match loaded.await {
            Ok(peer) => peer,
            Err(error) => return incoming.respond(refusal(&error)),
        };
        let ran = run::send(&peer, &words, None, cx).await;
        cx.update(|cx| {
            let response = match ran {
                Ok(answered) => match run::asked(&answered) {
                    Some(asked) => ask_in_window(peer, words, asked, cx),
                    None => answer(peer.host, answered),
                },
                Err(error) => refusal(&error),
            };
            incoming.respond(response);
        });
    })
    .detach();
}

/// The peer wants a confirm: this computer's front window asks, never a
/// flag or the socket. The command line is told where to look.
fn ask_in_window(peer: Peer, words: Vec<String>, asked: run::Asked, cx: &mut App) -> Response {
    let host = peer.host.clone();
    let text = asked.text.clone();
    let shown = crate::autopilot::windows(cx)
        .into_iter()
        .next()
        .is_some_and(|handle| {
            handle
                .update(cx, |view, window, cx| {
                    view.ask_peer_confirm(peer, words, asked, window, cx)
                })
                .unwrap_or(false)
        });
    if !shown {
        return Response::error(
            ErrorCode::WindowBusy,
            "The other computer wants a confirm, but no OFA window here can show it now",
        );
    }
    Response::Settings {
        reply: Reply::PeerRun {
            answer: serde_json::json!({
                "confirm": "in_window",
                "host": host,
                "text": text,
            }),
            host,
            status: 428,
        },
    }
}

fn answer(host: String, answered: Answered) -> Response {
    let size = serde_json::to_vec(&answered.body).map_or(usize::MAX, |bytes| bytes.len());
    if size > MAX_ANSWER {
        return Response::error(
            ErrorCode::Failed,
            "The other computer's answer is larger than OFA passes on; narrow the command",
        );
    }
    Response::Settings {
        reply: Reply::PeerRun {
            answer: answered.body,
            host,
            status: answered.status,
        },
    }
}

fn refusal(error: &Error) -> Response {
    let code = match error {
        Error::NotPaired => ErrorCode::NotFound,
        Error::Ambiguous { .. } | Error::PeerRunSize { .. } => ErrorCode::InvalidRequest,
        Error::Unsupported => ErrorCode::Unsupported,
        Error::Locked => ErrorCode::Busy,
        _ => ErrorCode::Failed,
    };
    Response::error(code, error.to_string())
}
