//! `status`, `app`, `window`, `ui`, and `run`.
use super::{Context, Output, send, unexpected};
use crate::{
    cli::control::{AppCommand, AutostartCommand, UiCommand, WindowCommand},
    control::protocol::{
        Request, Response,
        app::{AppOp, AutostartAction, CommandOp, Reply, Status, UiOp, WindowInfo, WindowOp},
    },
};
use std::fmt::Write as _;

fn describe_window(window: &WindowInfo, text: &mut String) {
    let _ = writeln!(
        text,
        "{}{} {} ({}x{}{})",
        if window.active { "*" } else { " " },
        window.id,
        window.title,
        window.width.round(),
        window.height.round(),
        if window.fullscreen {
            ", full screen"
        } else {
            ""
        },
    );
    if let Some(workspace) = &window.workspace {
        let _ = writeln!(text, "    workspace {workspace}");
    }
    for host in &window.hosts {
        let _ = writeln!(
            text,
            "    {} {} ({}): {}",
            if host.selected { ">" } else { " " },
            host.label,
            host.id,
            host.status
        );
    }
}

pub(super) fn status(context: &Context) -> crate::Result<Output> {
    let response = send(&Request::Status(context.caller()?))?;
    let Response::Status(status) = response else {
        return Err(super::rejected(response));
    };
    let Status {
        version,
        protocol,
        pid,
        browser_tabs,
        windows,
    } = &status;
    let mut text = format!(
        "OFA {version} is running (pid {pid}, control protocol {protocol}{})\n",
        if *browser_tabs {
            ""
        } else {
            ", pages open in the system browser"
        }
    );
    if *protocol != crate::control::protocol::PROTOCOL_VERSION {
        let _ = writeln!(
            text,
            "This command line speaks protocol {}; update the older of the two.",
            crate::control::protocol::PROTOCOL_VERSION
        );
    }
    if windows.is_empty() {
        text.push_str("No window is open\n");
    }
    for window in windows {
        describe_window(window, &mut text);
    }
    Output::data(text.trim_end(), &status)
}

pub(super) fn app(command: AppCommand, context: &Context) -> crate::Result<Output> {
    context.act(
        Request::App,
        match command {
            AppCommand::Focus => AppOp::Focus,
            AppCommand::Hide => AppOp::Hide,
            AppCommand::Quit => AppOp::Quit,
        },
    )
}

pub(super) fn autostart(command: AutostartCommand, context: &Context) -> crate::Result<Output> {
    let action = match command {
        AutostartCommand::Disable => AutostartAction::Disable,
        AutostartCommand::Enable => AutostartAction::Enable,
        AutostartCommand::Status => AutostartAction::Status,
    };
    if action != AutostartAction::Status {
        return context.act(Request::App, AppOp::Autostart { action });
    }
    match context.call(Request::App, AppOp::Autostart { action })? {
        Response::App {
            reply: Reply::Autostart { status },
        } => Output::data(autostart_text(&status), &status),
        response => Err(unexpected(response)),
    }
}

/// `ofa autostart status` as text.
pub(super) fn autostart_text(status: &crate::autostart::Status) -> String {
    use crate::autostart::Unit;
    let mut lines = vec![match (status.enabled, status.confirmed) {
        (true, true) => "Start at boot: on".to_owned(),
        (true, false) => {
            "Start at boot: on, but not confirmed in Settings; remote control waits for login"
                .to_owned()
        }
        (false, _) => "Start at boot: off".to_owned(),
    }];
    lines.push(
        match status.active {
            true => "Service: running",
            false => "Service: not running",
        }
        .to_owned(),
    );
    lines.push(match &status.unit {
        Unit::Missing => "Unit: none yet; turning it on writes one".to_owned(),
        Unit::Packaged => "Unit: installed by the package".to_owned(),
        Unit::User { exec, exists: true } => format!("Unit: starts {}", exec.display()),
        Unit::User {
            exec,
            exists: false,
        } => format!(
            "Unit: starts {}, which no longer exists; turn start at boot on again",
            exec.display()
        ),
    });
    lines.push(
        match status.linger {
            Some(true) => "Lingering: on",
            Some(false) if status.enabled => {
                "Lingering: off; logging out ends Herdr and its terminals (run: loginctl enable-linger)"
            }
            Some(false) => "Lingering: off",
            None => "Lingering: unknown",
        }
        .to_owned(),
    );
    lines.push(
        match status.remote_before_login {
            true => "Remote control before login: allowed",
            false => "Remote control before login: off",
        }
        .to_owned(),
    );
    lines.join("\n")
}

pub(super) fn window(command: WindowCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        WindowCommand::List => WindowOp::List,
        WindowCommand::New { session } => WindowOp::New { session },
        WindowCommand::Focus { id } => {
            let context = Context {
                window: Some(id),
                ..context.clone()
            };
            return context.act(Request::Window, WindowOp::Focus);
        }
        WindowCommand::Close { .. } => {
            return Err(crate::Error::ControlRejected {
                code: crate::control::ErrorCode::InvalidRequest,
                message:
                    "Close a window in OFA, or from a paired device with remote confirm enabled"
                        .into(),
            });
        }
        WindowCommand::Fullscreen(switch) => WindowOp::Fullscreen { switch },
        WindowCommand::Size(size) => WindowOp::Size { size },
        WindowCommand::Detach => WindowOp::Detach,
        WindowCommand::Reconnect => WindowOp::Reconnect,
    };
    match context.call(Request::Window, op)? {
        Response::Done { message } => Ok(Output::message(message)),
        Response::App {
            reply: Reply::Windows { windows },
        } => {
            let mut text = String::new();
            for window in &windows {
                describe_window(window, &mut text);
            }
            if windows.is_empty() {
                text.push_str("No window is open");
            }
            Output::data(text.trim_end(), &windows)
        }
        Response::App {
            reply: Reply::Size { width, height },
        } => Output::data(
            format!("{}x{}", width.round(), height.round()),
            &serde_json::json!({ "width": width, "height": height }),
        ),
        response => Err(unexpected(response)),
    }
}

pub(super) fn ui(command: UiCommand, context: &Context) -> crate::Result<Output> {
    let op = match command {
        UiCommand::Sidebar(switch) => UiOp::Sidebar { switch },
        UiCommand::StatusBar(switch) => UiOp::StatusBar { switch },
        UiCommand::FontSize(size) => UiOp::FontSize { size },
    };
    match context.call(Request::Ui, op)? {
        Response::Done { message } => Ok(Output::message(message)),
        Response::App {
            reply: Reply::FontSize { points },
        } => Output::data(
            format!("Terminal font size {points}"),
            &serde_json::json!({ "points": points }),
        ),
        response => Err(unexpected(response)),
    }
}

pub(super) fn run_command(name: &str, context: &Context) -> crate::Result<Output> {
    if !crate::controls::COMMANDS
        .iter()
        .any(|info| info.name == name)
    {
        return Err(crate::Error::ControlRejected {
            code: crate::control::ErrorCode::NotFound,
            message: format!("No command is named {name}; `ofa commands` lists them"),
        });
    }
    context.act(
        Request::Command,
        CommandOp::Run {
            name: name.to_owned(),
        },
    )
}

/// Asks a headless OFA of this user (the boot service) to show on this
/// launch's display. True when it took over or is already switching, so
/// this launch exits; false when none answers or the one running is not
/// headless, so this launch goes on as before.
#[cfg(target_os = "linux")]
pub(crate) fn hand_over(env: std::collections::BTreeMap<String, String>) -> bool {
    let context = Context::new(false, None);
    match context.act(Request::App, AppOp::Show { env }) {
        Ok(output) => {
            println!("{}", output.parts().0);
            true
        }
        Err(crate::Error::ControlRejected {
            code: crate::control::ErrorCode::Busy,
            ..
        }) => true,
        Err(_) => false,
    }
}
