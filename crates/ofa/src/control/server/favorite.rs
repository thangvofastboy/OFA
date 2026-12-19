//! `favorite`: star or unstar an agent, or list the starred panes, on the
//! host the window shows. A pane of another session is refused rather than
//! starred in the wrong one.
use super::{claude::pane_of, in_window};
use crate::{
    HerdrWindow,
    control::protocol::{
        Call, Caller, ErrorCode, Response,
        favorite::{FavoriteOp, Reply},
    },
    i18n::tr,
};
use gpui::{App, Context};
use std::path::Path;

pub(super) fn serve(call: Call<FavoriteOp>, cx: &mut App) -> Response {
    let Call { caller, op } = call;
    in_window(&caller, cx, |view, _, cx| answer(view, &caller, op, cx))
}

fn answer(
    view: &mut HerdrWindow,
    caller: &Caller,
    op: FavoriteOp,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    if let Some(daemon) = caller.daemon_socket.as_deref()
        && !view.shows_daemon(Path::new(daemon))
    {
        return Response::error(
            ErrorCode::WorkspaceNotFound,
            tr(
                "This window shows another Herdr session than yours; `ofa window list` shows the others",
            ),
        );
    }
    let (favorite, pane) = match op {
        FavoriteOp::Status {} => {
            return Response::Favorite {
                reply: Reply::Status {
                    panes: view.starred_panes(cx),
                },
            };
        }
        FavoriteOp::Set { favorite, pane } => match pane_of(pane, caller) {
            Ok(pane) => (favorite, pane),
            Err(response) => return response,
        },
    };
    if !view.star_agent(view.selected_endpoint, &pane, favorite, cx) {
        return Response::error(
            ErrorCode::NotFound,
            format!("No agent runs in pane {pane} on the window's host"),
        );
    }
    Response::Favorite {
        reply: Reply::Changed { favorite, pane },
    }
}

#[cfg(test)]
mod tests;
