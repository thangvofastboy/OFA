//! `remote peer run`: finds the paired computer, then reaches it and runs
//! the words there on the background executor. The peer's terminal secret,
//! held in this app's memory, is copied for the job and its refusals counted.
use super::super::socket;
use crate::{
    control::{
        Via,
        protocol::{Caller, ErrorCode, Response, settings::Reply},
    },
    remote::peer::{Error, link::Answered, run, secret::Secrets},
};
use gpui::App;
use std::sync::atomic::AtomicBool;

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
        let secret = cx.update(|cx| {
            cx.try_global::<Secrets>()
                .and_then(|secrets| secrets.copy(&peer.host))
        });
        let sent = secret.is_some();
        let host = peer.host.clone();
        let ran = cx
            .background_executor()
            .spawn(async move { run::run(&peer, &words, secret.as_ref(), &AtomicBool::new(false)) })
            .await;
        cx.update(|cx| {
            if sent && cx.has_global::<Secrets>() {
                let secrets = cx.global_mut::<Secrets>();
                match &ran {
                    Err(Error::SecretRefused) => {
                        secrets.refused(&host);
                    }
                    Ok(_) => secrets.accepted(&host),
                    Err(_) => {}
                }
            }
            incoming.respond(match ran {
                Ok(answered) => answer(host, answered),
                Err(error) => refusal(&error),
            });
        });
    })
    .detach();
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
