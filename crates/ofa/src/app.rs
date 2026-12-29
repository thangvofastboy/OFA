//! Process bootstrap and window opening. CLI parsing and the updater helper
//! run before GPUI starts, so an invalid option or `--build-info` exits without
//! ever creating a window.

use crate::i18n::trf;
use crate::{
    APP_VERSION, HerdrWindow, Hide, HideOthers, Quit, ShowAll, ShowLogs, ShowUserGuide,
    WINDOW_TITLE, app_icon, bind_keys, cli,
    config::{Config, Theme},
    diagnostics, icons, log_window, menus, titlebar, updater,
};
#[cfg(feature = "integration-test")]
use crate::{performance, smoke};
use anyhow::Result;
use gpui::{prelude::*, *};
use herdr_client::ConnectTarget;

/// The Vietnamese user guide, kept in one place so the app cannot drift from it.
pub(crate) const USER_GUIDE_PAGE: &str =
    "https://github.com/thangvofastboy/OFA/blob/main/docs/user-guide.md";

/// The first frame must not use default density while disk settings load.
/// Load before the UI event loop; later windows reuse the last validated pair.
#[derive(Clone, Default)]
pub(crate) struct InitialAppearance {
    pub config: Config,
    pub theme: Theme,
    pub error: Option<String>,
}

impl Global for InitialAppearance {}

impl InitialAppearance {
    fn load(load: impl FnOnce() -> crate::Result<Config>, light: bool) -> Self {
        match load().and_then(|config| Ok((config.theme(light)?, config))) {
            Ok((theme, config)) => Self {
                config,
                theme,
                error: None,
            },
            Err(error) => Self {
                error: Some(trf("Load GUI config: {}", &[&error])),
                ..Self::default()
            },
        }
    }
}

/// Whether the appearance is light, which picks the side of a
/// `light:…,dark:…` theme and Herdr's light palette.
pub(crate) fn light_appearance(cx: &App) -> bool {
    // `[theme_schedule]` picks the side by the clock instead.
    if let Some(light) = crate::config::theme_schedule::light_now() {
        return light;
    }
    matches!(
        cx.window_appearance(),
        WindowAppearance::Light | WindowAppearance::VibrantLight
    )
}

/// How often `[theme_schedule]` is checked: a switch lands within this of
/// its time, at the cost of one clock read per tick.
const SCHEDULE_TICK: std::time::Duration = std::time::Duration::from_secs(30);

/// Re-applies every window's appearance when `[theme_schedule]` moves to the
/// other side, as a change of the system appearance does.
fn watch_theme_schedule(cx: &mut App) {
    cx.spawn(async move |cx| {
        let mut last = crate::config::theme_schedule::light_now();
        loop {
            cx.background_executor().timer(SCHEDULE_TICK).await;
            let now = crate::config::theme_schedule::light_now();
            if now == last {
                continue;
            }
            last = now;
            cx.update(|cx| {
                for handle in cx.windows() {
                    if let Some(handle) = handle.downcast::<HerdrWindow>() {
                        let _ = handle.update(cx, |view, _, cx| {
                            view.apply_shared_theme(cx);
                            view.apply_system_theme(cx);
                            cx.notify();
                        });
                    }
                }
                crate::settings_window::appearance_changed(cx);
            });
        }
    })
    .detach();
}

/// Startup reads settings before the event loop, when the system appearance
/// is not yet known, so a theme that follows it has both sides resolved and
/// the first frame picks one without any disk work on the UI thread.
struct StartupAppearance {
    dark: InitialAppearance,
    light: Option<Theme>,
}

impl StartupAppearance {
    fn load(load: impl FnOnce() -> crate::Result<Config>) -> Self {
        let dark = InitialAppearance::load(load, false);
        let light = (dark.error.is_none()
            && crate::config::ThemeName::follows_system(&dark.config.theme))
        .then(|| dark.config.theme(true))
        .and_then(|theme| {
            theme
                .inspect_err(|error| tracing::warn!(%error, "Could not load the light theme"))
                .ok()
        });
        Self { dark, light }
    }

    fn select(self, light: bool) -> InitialAppearance {
        match self.light {
            Some(theme) if light => InitialAppearance { theme, ..self.dark },
            _ => self.dark,
        }
    }
}

/// Opens one main window onto `target`. Every window is an independent client
/// of that daemon: its own connection, surface lease, and workspace focus.
pub(crate) fn open_window(
    target: ConnectTarget,
    updater: updater::Updater,
    cx: &mut App,
    #[cfg(feature = "integration-test")] fixture: bool,
) -> Result<WindowHandle<HerdrWindow>> {
    open_window_placed(
        target,
        updater,
        None,
        cx,
        #[cfg(feature = "integration-test")]
        fixture,
    )
}

/// Where a window opens and the display its bounds refer to.
pub(crate) type Placement = (Bounds<Pixels>, Option<DisplayId>);

/// Opens a main window at `placement`, or where the next one goes.
fn open_window_placed(
    target: ConnectTarget,
    updater: updater::Updater,
    placement: Option<Placement>,
    cx: &mut App,
    #[cfg(feature = "integration-test")] fixture: bool,
) -> Result<WindowHandle<HerdrWindow>> {
    let (bounds, display_id) = placement.unwrap_or_else(|| {
        // Cascade rather than stack windows exactly, so a new one is visible at once.
        let existing = cx
            .windows()
            .iter()
            .filter(|handle| handle.downcast::<HerdrWindow>().is_some())
            .count();
        let step = px(28. * existing.min(6) as f32);
        let mut bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
        bounds.origin += point(step, step);
        crate::window_state::WindowState::placement(bounds, cx)
    });
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id,
            window_min_size: Some(size(px(640.), px(400.))),
            titlebar: Some(titlebar::options(WINDOW_TITLE)),
            app_owns_titlebar_drag: cfg!(target_os = "macos"),
            app_id: Some(crate::constants::APP_ID.into()),
            ..Default::default()
        },
        |window, cx| {
            cx.new(|cx| {
                let mut view = HerdrWindow::new(
                    target,
                    window,
                    cx,
                    #[cfg(feature = "integration-test")]
                    fixture,
                );
                view.updater = updater;
                crate::window_state::WindowState::observe(window, cx);
                #[cfg(target_os = "linux")]
                view.announce_prelogin(cx);
                view
            })
        },
    )
}

/// The app's one sound worker. Each window holds its own connection and the
/// daemon sends every notification to each of them, so a worker per window
/// played one notification once per open window.
struct SharedSound(std::rc::Rc<crate::sound::Service>);

impl Global for SharedSound {}

fn shared_sound(cx: &mut App) -> std::rc::Rc<crate::sound::Service> {
    if let Some(shared) = cx.try_global::<SharedSound>() {
        return shared.0.clone();
    }
    let sound = std::rc::Rc::new(crate::sound::Service::new());
    cx.set_global(SharedSound(sound.clone()));
    sound
}

/// Opens another window from inside the focused window's own update.
pub(crate) fn open_additional_window(target: ConnectTarget, cx: &mut App) {
    open_additional_window_then(target, None, |_, _, _| {}, |_| {}, cx);
}

/// Opens another window at `placement` from inside a window's own update,
/// then runs `then` on it before it is shown in front, or `failed` when it
/// cannot be opened.
pub(crate) fn open_additional_window_then(
    target: ConnectTarget,
    placement: Option<Placement>,
    then: impl FnOnce(&mut HerdrWindow, &mut Window, &mut Context<HerdrWindow>) + 'static,
    failed: impl FnOnce(&mut App) + 'static,
    cx: &mut App,
) {
    cx.defer(move |cx| {
        let opened = open_window_placed(
            target,
            updater::Updater::secondary(),
            placement,
            cx,
            #[cfg(feature = "integration-test")]
            false,
        );
        let sound = shared_sound(cx);
        match opened {
            Ok(handle) => {
                let _ = handle.update(cx, |view, window, cx| {
                    view.use_sound(sound);
                    then(view, window, cx);
                    window.activate_window();
                });
            }
            Err(_) => {
                tracing::error!("Unable to open an additional OFA window");
                failed(cx);
            }
        }
    });
}

pub(crate) fn run() -> std::process::ExitCode {
    use cli::{LaunchMode, LaunchOptions};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(exit) = updater::run_helper(&args) {
        return exit;
    }
    #[cfg(unix)]
    if let Some(exit) = crate::setup_relay::run_helper(&args) {
        return exit;
    }
    // A control command asked for JSON gets its usage errors as JSON too.
    let json_errors = cli::control::wants_json(&args);
    let LaunchOptions { target, mode } = match LaunchOptions::parse(args) {
        Ok(options) => options,
        Err(error) if json_errors => {
            println!(
                "{}",
                serde_json::json!({ "error": { "code": "usage", "message": error.to_string() } })
            );
            return std::process::ExitCode::from(2);
        }
        Err(error) => {
            eprintln!(
                "{error}\nUsage: ofa [--socket CLIENT_SOCKET | --session NAME [--dev]]\n       ofa browser open URL [--workspace ID] [--no-focus]\n       ofa COMMAND ... (see ofa --help)"
            );
            return std::process::ExitCode::from(2);
        }
    };
    if let LaunchMode::Control(invocation) = mode {
        return crate::control::run(*invocation);
    }
    // A separate app of its own: no daemon, control socket, stores, or updater.
    #[cfg(feature = "mockup")]
    if let LaunchMode::Mockup(options) = mode {
        return crate::mockup::run(options);
    }
    if mode == LaunchMode::BuildInfo {
        print!("{}", cli::build_info());
        return std::process::ExitCode::SUCCESS;
    }
    if mode == LaunchMode::Help {
        println!(
            "ofa [--socket CLIENT_SOCKET | --session NAME [--dev]]\nConnects to Local and saved SSH hosts; never installs remote software.\nStarts the local Herdr daemon if needed; never stops it.\nExplicit --socket and --dev targets are attach-only; --socket isolates the GUI to one existing daemon."
        );
        println!(
            "  --build-info        Print the executable's build identity without starting the GUI"
        );
        #[cfg(target_os = "linux")]
        println!(
            "  --headless          Run with no display, as the boot service does (Linux only)"
        );
        println!(
            "  browser open URL    Show URL in a browser tab of the running app (see browser --help)"
        );
        println!("\nCommands for the running app (each with --help):");
        for (name, summary) in cli::control::FAMILIES {
            println!("  {name:<18}{summary}");
        }
        #[cfg(feature = "integration-test")]
        println!(
            "  --integration-test  Run native GUI checks (requires explicit --socket)\n  --sidebar-test      Run native sidebar fixtures without connecting to a daemon\n  --performance-test  Measure native dense-terminal hover/scroll without a daemon (macOS)"
        );
        #[cfg(feature = "mockup")]
        println!(
            "  --mockup [--feedback PATH]\n                      Compare the UI variants built in from OFA_MOCKUP_FILE; must come first"
        );
        return std::process::ExitCode::SUCCESS;
    }
    // A launch at a display hands over to a headless OFA of this user and
    // exits before it binds anything; one it names its own daemon for keeps
    // its target.
    #[cfg(target_os = "linux")]
    if mode == LaunchMode::Normal
        && matches!(target, ConnectTarget::Local)
        && (std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some())
        && crate::control::hand_over(crate::window_mode::Session::here())
    {
        return std::process::ExitCode::SUCCESS;
    }
    #[cfg(feature = "integration-test")]
    let integration_test = mode == LaunchMode::Integration;
    #[cfg(feature = "integration-test")]
    let sidebar_test = mode == LaunchMode::Sidebar;
    #[cfg(feature = "integration-test")]
    let performance_test = mode == LaunchMode::Performance;
    #[cfg(feature = "integration-test")]
    if !mode.personal() {
        smoke::EXIT_CODE.store(1, std::sync::atomic::Ordering::SeqCst);
    }
    let startup_failed = std::rc::Rc::new(std::cell::Cell::new(false));
    if let Err(error) = diagnostics::init() {
        eprintln!("Unable to initialize diagnostics: {error}");
        return std::process::ExitCode::FAILURE;
    }
    // SSH children use the login shell's `ssh` and agent, as the daemon does:
    // launchd's would miss keys such as a security key held by another agent.
    herdr_client::set_command_environment(crate::login_env::apply);
    tracing::info!(
        version = APP_VERSION,
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        "GPUI client starting"
    );
    // Only read first-frame settings here. Migration, defaults refresh, and font
    // discovery run after opening; CLI and fixtures skip personal settings.
    let appearance = if mode.personal() {
        // Before anything resolves a config path or the daemon's socket.
        crate::login_env::adopt_config_home();
        let started = std::time::Instant::now();
        let appearance = StartupAppearance::load(Config::load_startup);
        crate::i18n::init(appearance.dark.config.language);
        tracing::debug!(
            elapsed_us = started.elapsed().as_micros() as u64,
            "Startup appearance loaded"
        );
        appearance
    } else {
        StartupAppearance {
            dark: InitialAppearance::default(),
            light: None,
        }
    };
    let failed = startup_failed.clone();
    let window_state = mode.personal().then(crate::window_state::WindowState::load);
    // Fixtures never ask about, or touch, agent configuration.
    let agent_skill = if mode.personal() {
        crate::agent_skill::AgentSkill::load()
    } else {
        crate::agent_skill::AgentSkill::default()
    };
    // Fixtures start with no tabs and never write the file.
    let browser_tabs = if mode.personal() {
        crate::browser::Store::load()
    } else {
        crate::browser::Store::default()
    };
    // Nor with usage Keychain grants, so a fixture never makes macOS ask.
    let keychain_grants = if mode.personal() {
        crate::usage::KeychainGrants::load()
    } else {
        crate::usage::KeychainGrants::default()
    };
    // Nor with saved editor groups, which they would overwrite.
    let group_layouts = if mode.personal() {
        crate::browser::Layouts::load()
    } else {
        crate::browser::Layouts::default()
    };
    // Nor with the saved texts, which the user would lose.
    let saved_texts = if mode.personal() {
        crate::saved_texts::SavedTexts::load()
    } else {
        crate::saved_texts::SavedTexts::default()
    };
    // Nor with the user's unsent chat drafts.
    let chat_drafts = if mode.personal() {
        crate::chat::drafts::Drafts::load()
    } else {
        crate::chat::drafts::Drafts::default()
    };
    // Nor with the user's favorite agents.
    let agent_favorites = if mode.personal() {
        crate::agent_favorites::AgentFavorites::load()
    } else {
        crate::agent_favorites::AgentFavorites::default()
    };
    // Nor with the user's worktree notes, which they would overwrite.
    let worktree_notes = if mode.personal() {
        crate::worktree_notes::Notes::load()
    } else {
        crate::worktree_notes::Notes::default()
    };
    // Nor with which palette rows the user chooses.
    let palette_frecency = if mode.personal() {
        crate::palette::Frecency::load()
    } else {
        crate::palette::Frecency::default()
    };
    // Nor with the user's companies, whose files they would follow.
    let companies = if mode.personal() {
        crate::company::Companies::load()
    } else {
        crate::company::Companies::default()
    };
    // Nor with what the user left out of search.
    let search_exclusions = if mode.personal() {
        crate::search_scope::Exclusions::load()
    } else {
        crate::search_scope::Exclusions::default()
    };
    // Nor with where the user's worktrees went.
    let dispatch_history = if mode.personal() {
        crate::dispatch::History::load()
    } else {
        crate::dispatch::History::default()
    };
    platform_for_launch_mode(&mode)
        .with_assets(icons::Icons)
        .run(move |cx| {
            crate::bundled_fonts::install(cx);
            let window_count = window_state.as_ref().map_or(1, |state| state.count());
            if let Some(state) = window_state {
                state.install(cx);
            }
            browser_tabs.install(cx);
            group_layouts.install(cx);
            worktree_notes.install(cx);
            saved_texts.install(cx);
            chat_drafts.install(cx);
            agent_favorites.install(cx);
            palette_frecency.install(cx);
            search_exclusions.install(cx);
            dispatch_history.install(cx);
            companies.install(cx);
            agent_skill.install_global(cx);
            keychain_grants.install(cx);
            // Before remote control starts, so its first call already waits.
            #[cfg(target_os = "linux")]
            if mode == LaunchMode::Headless {
                let login = crate::remote::Login::watch();
                cx.set_global(login.clone());
                crate::window_mode::install(target.clone(), login, cx);
            }
            // Only the user's own app answers agents; native test modes stay private.
            if mode.personal() {
                crate::control::install(cx);
                // Nor do they record into the user's run timelines.
                crate::ledger::install();
                crate::cost::install();
                crate::guard::install();
                crate::routines::install(cx);
                crate::autopilot::install(cx);
                crate::tasks::install(cx);
                crate::remote::install(cx);
                crate::discord::install(cx);
                crate::company::Spend::install(cx);
                crate::company::install_alerts(cx);
                crate::window::system_notifications::install(cx);
                crate::housekeeping::schedule::install(cx);
            }
            crate::config::theme_schedule::set(appearance.dark.config.theme_schedule);
            crate::config::corners::set_percent(appearance.dark.config.corner_radius);
            cx.set_global(appearance.select(light_appearance(cx)));
            app_icon::install();
            crate::caffeine::install(cx);
            watch_theme_schedule(cx);
            #[cfg(target_os = "macos")]
            crate::app_badge::install(cx);
            cx.on_action(|_: &Quit, cx| {
                // Under the service, quitting leaves it serving phones headless.
                #[cfg(target_os = "linux")]
                if crate::window_mode::headless_capable(cx) {
                    crate::window_mode::go_headless(cx);
                    return;
                }
                cx.quit();
            });
            cx.on_action(|_: &Hide, cx| cx.hide());
            cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
            cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
            cx.on_action(|_: &ShowLogs, cx| log_window::open(cx));
            cx.on_action(|_: &ShowUserGuide, cx| cx.open_url(USER_GUIDE_PAGE));
            bind_keys(cx);
            menus::install(cx);
            cx.on_window_closed(move |cx, _| {
                if cx.windows().is_empty() {
                    // A headless launch switches modes or goes headless instead.
                    #[cfg(target_os = "linux")]
                    if crate::window_mode::last_window_closed(cx) {
                        return;
                    }
                    #[cfg(feature = "integration-test")]
                    if performance_test {
                        std::process::exit(1);
                    }
                    cx.quit();
                }
            })
            .detach();
            // Native test modes, CLI invocations and a headless app never
            // start an updater worker: updates wait for a user at a display.
            if !mode.attended() {
                cx.set_global(crate::startup::Unattended);
            }
            let updater = if mode.attended() {
                updater::Updater::start(cx.global::<InitialAppearance>().config.updates.channel)
            } else {
                updater::Updater::default()
            };
            let opened = open_window(
                target.clone(),
                updater,
                cx,
                #[cfg(feature = "integration-test")]
                {
                    sidebar_test || performance_test
                },
            );
            match opened {
                Ok(_window) => {
                    if mode.personal() {
                        let sound = shared_sound(cx);
                        let _ = _window.update(cx, |view, _, _| {
                            view.use_sound(sound);
                        });
                        for _ in 1..window_count {
                            open_additional_window(target.clone(), cx);
                        }
                    }
                    #[cfg(feature = "integration-test")]
                    if performance_test {
                        performance::start(_window, cx);
                    }
                    #[cfg(feature = "integration-test")]
                    if integration_test {
                        smoke::start(_window, cx);
                    }
                    #[cfg(feature = "integration-test")]
                    if sidebar_test {
                        smoke::start_sidebar(_window, cx);
                    }
                }
                Err(error) => {
                    tracing::error!("Unable to open main window");
                    eprintln!("Unable to open OFA window: {error}");
                    failed.set(true);
                    #[cfg(feature = "integration-test")]
                    if performance_test {
                        std::process::exit(1);
                    }
                    cx.quit();
                }
            }
            cx.activate(true);
        });
    if startup_failed.get() {
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}

/// The platform for `mode`. Headless starts with no display on Linux,
/// the only system `--headless` parses on, and may switch to one later.
fn platform_for_launch_mode(mode: &cli::LaunchMode) -> Application {
    #[cfg(target_os = "linux")]
    if *mode == cli::LaunchMode::Headless {
        // gpui would quit by itself when the last window closes, which a
        // switch between modes does.
        return gpui_platform::linux(WindowingModes::all())
            .with_windowing(WindowingRequest::Headless)
            .with_quit_mode(QuitMode::Explicit);
    }
    let _ = mode;
    gpui_platform::application()
}

#[cfg(test)]
mod tests {
    use super::{Config, InitialAppearance, StartupAppearance, Theme};
    #[cfg(feature = "integration-test")]
    use super::{ConnectTarget, HerdrWindow};
    use crate::config::LayoutMode;
    #[cfg(feature = "integration-test")]
    use gpui::px;

    #[test]
    fn startup_appearance_loads_a_coherent_pair_and_reports_errors() {
        let appearance = InitialAppearance::load(
            || {
                let mut config = Config {
                    theme: "Nord".into(),
                    ..Default::default()
                };
                config.layout.mode = LayoutMode::from(crate::config::Density::Compact);
                Ok(config)
            },
            false,
        );
        assert_eq!(
            appearance.config.layout.mode,
            LayoutMode::from(crate::config::Density::Compact)
        );
        assert_eq!(Some(appearance.theme), Theme::builtin("Nord"));
        assert!(appearance.error.is_none());
        for appearance in [
            InitialAppearance::load(|| Err(crate::Error::MissingHome), false),
            InitialAppearance::load(
                || {
                    Ok(Config {
                        theme: "../invalid".into(),
                        ..Default::default()
                    })
                },
                false,
            ),
        ] {
            assert_eq!(
                appearance.config.layout.mode,
                LayoutMode::from(crate::config::Density::Normal)
            );
            assert_eq!(appearance.theme, Theme::default());
            assert!(appearance.error.is_some());
        }
    }

    #[test]
    fn startup_resolves_both_sides_so_the_first_frame_needs_no_disk_read() {
        let load = || {
            StartupAppearance::load(|| {
                Ok(Config {
                    theme: "light:Catppuccin Latte,dark:Nord".into(),
                    ..Default::default()
                })
            })
        };
        assert_eq!(
            Some(load().select(true).theme),
            Theme::builtin("Catppuccin Latte")
        );
        assert_eq!(Some(load().select(false).theme), Theme::builtin("Nord"));
        let single = StartupAppearance::load(|| {
            Ok(Config {
                theme: "Nord".into(),
                ..Default::default()
            })
        });
        assert!(single.light.is_none());
        assert_eq!(Some(single.select(true).theme), Theme::builtin("Nord"));
    }

    #[cfg(feature = "integration-test")]
    #[gpui::test]
    fn first_window_frame_uses_startup_layout(cx: &mut gpui::TestAppContext) {
        use crate::config::{Density, Style};
        for mode in [Density::Compact, Density::Normal, Density::Comfortable]
            .into_iter()
            .flat_map(|density| {
                [Style::Flat, Style::Rounded].map(|style| LayoutMode::new(density, style))
            })
        {
            let (view, cx) = cx.add_window_view(|window, cx| {
                let mut appearance = InitialAppearance::load(
                    || {
                        Ok(Config {
                            theme: "Nord".into(),
                            ..Default::default()
                        })
                    },
                    false,
                );
                appearance.config.layout.mode = mode;
                cx.set_global(appearance);
                HerdrWindow::new(
                    ConnectTarget::Socket("/unused-startup.sock".into()),
                    window,
                    cx,
                    true,
                )
            });
            // Draw immediately, without polling a background config completion.
            cx.update(|window, cx| {
                let state = view.read(cx);
                assert_eq!(state.config.layout.mode, mode);
                assert_eq!(Some(state.theme.clone()), Theme::builtin("Nord"));
                assert!(state.config_load.is_none());
                crate::sidebar::layout_tests::full_draw(window, cx).clear(cx);
            });
            let row = cx
                .debug_bounds("row-herdr")
                .unwrap_or_else(|| panic!("missing first-frame row"));
            // Rounded rows add padding inside their highlight and spacing
            // around it: a third of the density's gap, each, twice.
            assert_eq!(
                row.size.height,
                px(match (mode.density(), mode.style()) {
                    (Density::Compact, Style::Flat) => 16.,
                    (Density::Normal, Style::Flat) => 32.,
                    (Density::Comfortable, Style::Flat) => 40.,
                    (Density::Compact, Style::Rounded) => 16. + 2. + 2.,
                    (Density::Normal, Style::Rounded) => 32. + 4. + 4.,
                    (Density::Comfortable, Style::Rounded) => 40. + 6. + 6.,
                    (Density::Compact, Style::Pill) => 16. + 2. + 2.,
                    (Density::Normal, Style::Pill) => 32. + 4. + 4.,
                    (Density::Comfortable, Style::Pill) => 40. + 6. + 6.,
                })
            );
        }
    }
}
