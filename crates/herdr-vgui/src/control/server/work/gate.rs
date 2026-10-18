//! `gate run`: starts one quality gate on a run that one of the window's
//! orchestrator views lists, for the user, as its Run gates button does.
//! The gate's steps still pass the company's policy; one the matrix sets to
//! `confirm` waits for the user in the view.
use crate::{
    HerdrWindow,
    control::protocol::{ErrorCode, Response},
    gates::GateKind,
    orchestrator::GateRefusal,
};
use gpui::Context;

pub(super) fn run(
    view: &mut HerdrWindow,
    run: &str,
    gate: GateKind,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let run = run.trim();
    if run.is_empty() || run.chars().count() > crate::ledger::MAX_RUN_CHARS {
        return Response::error(ErrorCode::InvalidRequest, "Name the run with --run ID");
    }
    match view.start_gate(run, gate, cx) {
        Some(Ok(())) => Response::done(format!(
            "Started the {} gate on run {run}; `herdr-vgui gate status --run {run}` follows it",
            gate.key()
        )),
        Some(Err(refusal)) => Response::error(code(&refusal), refusal.to_string()),
        None => Response::error(
            ErrorCode::NotFound,
            format!(
                "No orchestrator in this window lists run {run}; open its repository's orchestrator first"
            ),
        ),
    }
}

fn code(refusal: &GateRefusal) -> ErrorCode {
    match refusal {
        GateRefusal::Busy => ErrorCode::Busy,
        GateRefusal::NotFound(_) => ErrorCode::NotFound,
        GateRefusal::Remote => ErrorCode::Unsupported,
        GateRefusal::NoGates | GateRefusal::NotOwned(_) => ErrorCode::Failed,
    }
}
