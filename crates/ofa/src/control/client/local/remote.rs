//! `remote`: `status` is answered here from the settings file and the paired
//! phones' file, whether or not OFA runs; `open` asks the running app for its
//! remote-control window. Neither prints a pairing code or a token.
use super::Output;
use crate::{
    cli::control::RemoteCommand,
    control::{
        client::Context,
        protocol::{Request, work::WorkOp},
    },
    remote::Report,
};

pub(in crate::control::client) fn remote(
    command: RemoteCommand,
    context: &Context,
) -> crate::Result<Output> {
    match command {
        RemoteCommand::Status => {
            let report = Report::read();
            Ok(Output::data(report.describe(), &report)?)
        }
        RemoteCommand::Open => context.act(Request::Work, WorkOp::RemoteOpen),
    }
}
