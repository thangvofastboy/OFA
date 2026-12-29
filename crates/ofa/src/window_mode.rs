//! A headless OFA (`ofa --headless`, the boot service) switches to its
//! user's display when they log in, and back to headless when they log out,
//! quit, or close the last window: the service keeps running. A switch
//! probes the display off the UI thread first, closes every window, asks
//! gpui for the new mode once none is open, and reopens one window. A failed
//! switch reopens in the mode it left. A launch with a display never
//! switches.
#[cfg(target_os = "linux")]
mod probe;
#[cfg(all(test, target_os = "linux"))]
mod tests;

#[cfg(target_os = "linux")]
pub(crate) use linux::*;

#[cfg(target_os = "linux")]
mod linux {
    use super::probe;
    use crate::{
        i18n::trf,
        remote::{Login, LoginState},
        window::Flash,
    };
    use gpui::{App, AsyncApp, GraphicalEnvironment, WindowingRequest};
    use herdr_client::ConnectTarget;
    use std::{
        collections::BTreeMap,
        ffi::OsString,
        path::PathBuf,
        time::{Duration, Instant},
    };

    /// The variables `app show` may carry, and only these.
    pub(crate) const ENV_ALLOWED: &[&str] = &[
        // keep-sorted start
        "DBUS_SESSION_BUS_ADDRESS",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        // keep-sorted end
    ];

    /// The longest value `app show` may carry for a variable.
    pub(crate) const MAX_VALUE: usize = 4096;

    /// How long `app show` waits for logind to report the login it follows.
    pub(crate) const LOGIN_WAIT: Duration = Duration::from_secs(15);

    /// How often the app checks whether the user's session is closing.
    const WATCH: Duration = Duration::from_secs(2);

    /// The user's display session, as a login hands it over.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub(crate) struct Session {
        pub(crate) dbus: Option<String>,
        pub(crate) display: Option<String>,
        pub(crate) runtime_dir: Option<PathBuf>,
        pub(crate) wayland: Option<String>,
    }

    #[derive(Debug, thiserror::Error)]
    pub(crate) enum SessionError {
        // keep-sorted start
        #[error("{name} is not a display variable")]
        NotAllowed { name: String },
        #[error("{name} holds a NUL byte")]
        Nul { name: String },
        #[error("XDG_RUNTIME_DIR must be an absolute path")]
        RelativeRuntimeDir,
        #[error("{name} is longer than {MAX_VALUE} bytes")]
        TooLong { name: String },
        // keep-sorted end
    }

    impl Session {
        /// The session `vars` name, refusing any other variable and any
        /// value out of bounds. An empty value counts as unset.
        pub(crate) fn from_vars(vars: &BTreeMap<String, String>) -> Result<Self, SessionError> {
            let mut session = Self::default();
            for (name, value) in vars {
                if !ENV_ALLOWED.contains(&name.as_str()) {
                    return Err(SessionError::NotAllowed {
                        name: name.chars().take(64).collect(),
                    });
                }
                if value.len() > MAX_VALUE {
                    return Err(SessionError::TooLong { name: name.clone() });
                }
                if value.contains('\0') {
                    return Err(SessionError::Nul { name: name.clone() });
                }
                let value = Some(value.clone()).filter(|value| !value.is_empty());
                match name.as_str() {
                    "DBUS_SESSION_BUS_ADDRESS" => session.dbus = value,
                    "DISPLAY" => session.display = value,
                    "WAYLAND_DISPLAY" => session.wayland = value,
                    _ => session.runtime_dir = value.map(PathBuf::from),
                }
            }
            if session
                .runtime_dir
                .as_ref()
                .is_some_and(|dir| !dir.is_absolute())
            {
                return Err(SessionError::RelativeRuntimeDir);
            }
            Ok(session)
        }

        /// This process's own display variables, for a launch handing over.
        pub(crate) fn here() -> BTreeMap<String, String> {
            ENV_ALLOWED
                .iter()
                .filter_map(|name| {
                    let value = std::env::var(name).ok()?;
                    Some(((*name).to_owned(), value))
                })
                .collect()
        }

        fn graphical(&self) -> GraphicalEnvironment {
            GraphicalEnvironment {
                wayland_display: self.wayland.clone().map(OsString::from),
                x11_display: self.display.clone().map(OsString::from),
                xdg_runtime_dir: self.runtime_dir.clone().map(PathBuf::into_os_string),
                activation_token: None,
            }
        }

        /// The variables programs OFA starts get while it shows on this session.
        pub(crate) fn vars(&self) -> Vec<(OsString, OsString)> {
            let mut vars = Vec::new();
            for (name, value) in [
                ("DBUS_SESSION_BUS_ADDRESS", self.dbus.as_deref()),
                ("DISPLAY", self.display.as_deref()),
                ("WAYLAND_DISPLAY", self.wayland.as_deref()),
            ] {
                if let Some(value) = value {
                    vars.push((name.into(), value.into()));
                }
            }
            if let Some(dir) = &self.runtime_dir {
                vars.push(("XDG_RUNTIME_DIR".into(), dir.clone().into_os_string()));
            }
            vars
        }
    }

    /// Where a switch goes.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) enum Next {
        Headless,
        Windowed(Session),
    }

    /// Why `app show` did not switch.
    #[derive(Debug, thiserror::Error)]
    pub(crate) enum ShowError {
        // keep-sorted start
        #[error("A switch is already under way")]
        Busy,
        #[error("This OFA was not started headless")]
        NotHeadless,
        #[error(transparent)]
        Session(#[from] SessionError),
        // keep-sorted end
    }

    /// What `app show` did.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Shown {
        /// It already shows on a display.
        AlreadyWindowed,
        /// The switch started: login check, probe, then windows.
        Switching,
    }

    /// The switching state of a headless launch; a launch with a display has none.
    pub(crate) struct WindowMode {
        login: Login,
        /// A switch waiting for the last window to close.
        pending: Option<Next>,
        target: ConnectTarget,
    }

    impl gpui::Global for WindowMode {}

    /// Makes this launch headless-capable and starts watching for logout.
    pub(crate) fn install(target: ConnectTarget, login: Login, cx: &mut App) {
        cx.set_global(WindowMode {
            login,
            pending: None,
            target,
        });
        cx.spawn(async move |cx: &mut AsyncApp| {
            loop {
                cx.background_executor().timer(WATCH).await;
                let closing = cx.update(|cx| {
                    let mode = cx.try_global::<WindowMode>()?;
                    let windowed = cx.graphical_environment().is_some();
                    let waiting = mode.login.state() == LoginState::WaitingForLogin;
                    Some(windowed && waiting && !mode.login.switching())
                });
                if closing == Some(true) {
                    cx.update(|cx| begin(Next::Headless, cx));
                }
            }
        })
        .detach();
    }

    /// Whether this launch switches rather than quits.
    pub(crate) fn headless_capable(cx: &App) -> bool {
        cx.has_global::<WindowMode>()
    }

    /// Starts switching to `vars`' display, once logind reports the login and
    /// the display answers.
    pub(crate) fn show(vars: &BTreeMap<String, String>, cx: &mut App) -> Result<Shown, ShowError> {
        let session = Session::from_vars(vars)?;
        let Some(mode) = cx.try_global::<WindowMode>() else {
            return Err(ShowError::NotHeadless);
        };
        if mode.login.switching() {
            return Err(ShowError::Busy);
        }
        if cx.graphical_environment().is_some() {
            return Ok(Shown::AlreadyWindowed);
        }
        let login = mode.login.clone();
        login.set_switching(true);
        cx.spawn(async move |cx: &mut AsyncApp| {
            let checked = cx
                .background_executor()
                .spawn(async move { checked(&login, &session).map(|()| session) })
                .await;
            cx.update(|cx| match checked {
                Ok(session) => begin(Next::Windowed(session), cx),
                Err(why) => {
                    tracing::warn!(%why, "Did not switch to the display");
                    end_switch(cx);
                }
            });
        })
        .detach();
        Ok(Shown::Switching)
    }

    /// Off the UI thread: logind reports the login, then the display answers.
    fn checked(login: &Login, session: &Session) -> Result<(), CheckError> {
        let until = Instant::now() + LOGIN_WAIT;
        while login.check_now() != LoginState::LoggedIn {
            if Instant::now() >= until {
                return Err(CheckError::NotLoggedIn);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if let Some(dir) = &session.runtime_dir
            && !owned_by_me(dir)
        {
            return Err(CheckError::NotOwnRuntimeDir);
        }
        probe::probe(session, probe::DEADLINE)?;
        Ok(())
    }

    /// Whether `dir` is a folder of this process's user, as the user's own
    /// runtime folder is; another user's would point the app at their display.
    pub(super) fn owned_by_me(dir: &std::path::Path) -> bool {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(dir)
            .is_ok_and(|meta| meta.is_dir() && meta.uid() == rustix::process::getuid().as_raw())
    }

    #[derive(Debug, thiserror::Error)]
    pub(crate) enum CheckError {
        #[error("logind reports no login of this user")]
        NotLoggedIn,
        #[error("XDG_RUNTIME_DIR is not this user's own folder")]
        NotOwnRuntimeDir,
        #[error(transparent)]
        Probe(#[from] probe::Error),
    }

    /// Switches to headless, as quitting and logging out do under the service.
    pub(crate) fn go_headless(cx: &mut App) {
        let Some(mode) = cx.try_global::<WindowMode>() else {
            return;
        };
        if mode.login.switching() || cx.graphical_environment().is_none() {
            return;
        }
        mode.login.set_switching(true);
        begin(Next::Headless, cx);
    }

    /// Closes every window; the switch goes on when the last one has closed.
    fn begin(next: Next, cx: &mut App) {
        if !cx.has_global::<WindowMode>() {
            return;
        }
        let mode = cx.global_mut::<WindowMode>();
        mode.login.set_switching(true);
        mode.pending = Some(next);
        let windows = cx.windows();
        if windows.is_empty() {
            last_window_closed(cx);
            return;
        }
        for window in windows {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    }

    /// What the app does when its last window has closed: `true` when this
    /// launch handled it (a switch goes on, or it goes headless rather than
    /// quitting), `false` when the app should quit as it always did.
    pub(crate) fn last_window_closed(cx: &mut App) -> bool {
        if !cx.has_global::<WindowMode>() {
            return false;
        }
        let next = match cx.global_mut::<WindowMode>().pending.take() {
            Some(next) => next,
            // The user closed the last window: the service keeps running.
            None if cx.graphical_environment().is_some() => Next::Headless,
            // A headless window closed on its own: open it again.
            None => {
                reopen(None, cx);
                return true;
            }
        };
        cx.global::<WindowMode>().login.set_switching(true);
        let request = match &next {
            Next::Headless => WindowingRequest::Headless,
            Next::Windowed(session) => WindowingRequest::Windowed(session.graphical()),
        };
        let task = cx.request_windowing(request);
        cx.spawn(async move |cx: &mut AsyncApp| {
            let result = task.await;
            cx.update(|cx| {
                let failed = match result {
                    Ok(()) => {
                        match &next {
                            Next::Windowed(session) => {
                                crate::login_env::set_session(session.vars())
                            }
                            Next::Headless => crate::login_env::set_session(Vec::new()),
                        }
                        None
                    }
                    Err(error) => {
                        tracing::warn!(%error, ?next, "Could not switch the window mode");
                        Some(trf("Could not switch to the display: {}", &[&error]))
                    }
                };
                reopen(failed, cx);
            });
        })
        .detach();
        true
    }

    /// Opens the window again and ends the switch, saying why it failed.
    fn reopen(failed: Option<String>, cx: &mut App) {
        let Some(target) = cx
            .try_global::<WindowMode>()
            .map(|mode| mode.target.clone())
        else {
            return;
        };
        match crate::app::open_window(
            target,
            crate::updater::Updater::default(),
            cx,
            #[cfg(feature = "integration-test")]
            false,
        ) {
            Ok(window) => {
                if let Some(text) = failed {
                    let _ =
                        window.update(cx, |view, _, cx| view.show_flash(Flash::warning(text), cx));
                }
            }
            Err(error) => tracing::error!(%error, "Could not open a window after a switch"),
        }
        end_switch(cx);
    }

    fn end_switch(cx: &mut App) {
        if let Some(mode) = cx.try_global::<WindowMode>() {
            mode.login.set_switching(false);
        }
    }
}
