//! `ofa favorite [status|on|off]`: queries or toggles favorite agent panes on
//! the targeted window's selected host.

use super::in_window;
use crate::{
    agent_favorites::AgentFavorites,
    control::protocol::{
        Call, Caller, ErrorCode, Response,
        favorite::{FavoriteOp, Reply},
    },
};
use gpui::App;

const MAX_PANE_ID: usize = 128;

fn pane_of(named: Option<String>, caller: &Caller) -> Result<String, Response> {
    let pane = named.or_else(|| caller.pane_id.clone()).ok_or_else(|| {
        Response::error(
            ErrorCode::InvalidRequest,
            "No pane: run this in a Herdr pane, or pass --pane ID",
        )
    })?;
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.');
    if pane.is_empty() || pane.len() > MAX_PANE_ID || !pane.chars().all(plain) {
        return Err(Response::error(
            ErrorCode::InvalidRequest,
            "That is not a pane ID",
        ));
    }
    Ok(pane)
}

pub(super) fn serve(call: Call<FavoriteOp>, cx: &mut App) -> Response {
    let Call { caller, op } = call;
    in_window(&caller, cx, |view, _, cx| {
        let endpoint_id = view.endpoints[view.selected_endpoint].id.clone();
        let Some(snapshot) = view.live.snapshot.as_deref() else {
            return Response::error(
                ErrorCode::Failed,
                "The window has no connected daemon snapshot yet",
            );
        };
        let boot_id = snapshot.boot_id.clone();
        match op {
            FavoriteOp::Status {} => Response::Favorite {
                reply: Reply::Status {
                    panes: AgentFavorites::panes(cx, &endpoint_id, &boot_id),
                },
            },
            FavoriteOp::Set { pane, favorite } => {
                let pane = match pane_of(pane, &caller) {
                    Ok(pane) => pane,
                    Err(err) => return err,
                };
                if !snapshot.agents.iter().any(|agent| agent.pane_id == pane) {
                    return Response::error(
                        ErrorCode::NotFound,
                        format!("No agent pane {pane} on this host"),
                    );
                }
                let result = AgentFavorites::set(cx, &endpoint_id, &boot_id, &pane, favorite);
                Response::Favorite {
                    reply: Reply::Changed {
                        pane,
                        favorite: result,
                    },
                }
            }
        }
    })
}
