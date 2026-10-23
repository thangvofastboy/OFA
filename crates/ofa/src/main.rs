// objc 0.2's selectors expand a legacy cargo-clippy cfg in the native test adapter.
#![cfg_attr(feature = "integration-test", allow(unexpected_cfgs))]

mod about;
mod actions;
mod agent_message;
mod agent_notes;
mod agent_pick;
mod agent_skill;
mod app;
#[cfg(any(target_os = "macos", test))]
mod app_badge;
mod app_icon;
mod assist;
pub(crate) mod aurora_glow;
mod autopilot;
mod avatars;
mod backdrop;
mod bell;
#[cfg(feature = "boat")]
mod boat;
mod browser;
mod caffeine;
mod caret;
mod checkpoint;
mod claude_status;
mod claude_swap;
mod cli;
pub(crate) mod clipboard;
mod close_modal;
// `cloud` is the machinery every provider shares; alone it offers nothing to add.
#[cfg(all(
    feature = "cloud",
    not(any(
        feature = "boat",
        feature = "coder",
        feature = "daytona",
        feature = "railway"
    ))
))]
compile_error!(
    "the `cloud` feature is enabled through a provider feature, such as `boat`, `coder`, `daytona`, or `railway`"
);
#[cfg(feature = "cloud")]
mod cloud;
mod code_index;
mod code_search;
mod code_server;
mod code_view;
#[cfg(feature = "coder")]
mod coder;
mod company;
mod config;
mod config_diagnostic;
mod config_sync;
mod connection;
mod constants;
mod contrast;
mod control;
mod controls;
mod copy_mode;
mod cost;
mod daemon;
#[cfg(feature = "daytona")]
mod daytona;
mod dependencies;
mod dependencies_panel;
pub(crate) mod devcontainer;
mod devices_overview;
mod diagnostics;
mod dialog_input;
mod digest;
mod discord;
mod dispatch;
mod doc_outline;
mod editor;
mod endpoint;
mod error;
mod extensions;
mod fan_out;
mod find;
pub(crate) mod floating_pip;
mod fold;
mod font_picker;
mod fonts;
mod gates;
mod git;
pub(crate) mod git_canvas;
mod github;
mod group_menu;
mod group_terminals;
mod guard;
mod herdr_settings;
mod i18n;
mod icon_font_notice;
mod icons;
pub(crate) mod infinite_canvas;
mod input;
mod integrations;
mod keymap;
mod ledger;
mod lenient;
mod lessons;
mod linear_key;
mod links;
mod listening_ports;
mod local_path;
mod log_window;
mod login_env;
mod menu;
mod menus;
mod merged_cleanup;
pub(crate) mod minimap;
#[cfg(feature = "mockup")]
mod mockup;
mod motion;
mod navigation;
mod network_quality;
mod notebook;
mod notifications;
mod orchestrator;
mod osc52;
mod palette;
mod pane_menu;
mod pane_move;
mod panel_resize;
mod personas;
mod plugin_values;
mod policy;
mod port_forward;
mod power;
mod pr_actions;
mod preferences;
mod presentation;
mod processes;
mod progress;
mod project_files;
mod pull_request;
pub(crate) mod radial_menu;
#[cfg(feature = "railway")]
mod railway;
mod release_notes;
mod remote;
mod remote_browser;
mod reorder;
mod repo_items;
mod review;
mod routines;
mod scrollback;
mod search_input;
mod sessions;
mod settings_panel;
mod settings_window;
#[cfg(unix)]
mod setup_relay;
mod sidebar;
mod sidebar_groups;
mod skill_library;
mod smooth_scroll;
mod sound;
mod state;
mod state_file;
mod storage_warning;
mod system_load;
mod tab_menu;
mod teleport;
mod terminal;
mod terminal_notes;
mod terminal_painter;
mod theme_picker;
mod titlebar;
mod toggles;
mod undo;
mod update_panel;
mod updater;
mod usage;
mod user_guide_window;
mod window;
mod window_state;
mod worktree;
mod worktree_banner;
mod worktree_notes;
mod worktree_scripts;
pub(crate) mod zen_mode;

#[cfg(feature = "integration-test")]
mod performance;
#[cfg(feature = "integration-test")]
mod smoke;
#[cfg(all(test, unix))]
mod test_executable;

pub use error::{Error, Result};

pub(crate) use {
    actions::{
        CheckForUpdates, Hide, HideOthers, Minimize, PlaySound, Quit, RunCommand, ShowAll,
        ShowHerdrNotDetected, ShowLogs, ShowUpdatePreview, ShowUserGuide, bind_keys,
    },
    app::open_additional_window,
    constants::{APP_VERSION, RELEASE_BUILD, TAB_HEIGHT, TAB_WIDTH, WINDOW_TITLE},
    menus::menus,
    navigation::{NavigationTarget, OwnedNavigationTarget},
    window::HerdrWindow,
};

// Re-exported at the root because they are referenced crate-wide; the domain
// modules below are where they are defined and changed.
#[cfg(feature = "integration-test")]
pub(crate) use app::open_window;
// Only the macOS smoke checks drive the connection status from the root.
#[cfg(all(feature = "integration-test", target_os = "macos"))]
pub(crate) use state::ConnectionStatus;

pub(crate) use {controls::Command, state::LiveState, terminal::WheelAccumulator};

fn main() -> std::process::ExitCode {
    let exit = app::run();
    if exit != std::process::ExitCode::SUCCESS {
        return exit;
    }
    #[cfg(feature = "integration-test")]
    return std::process::ExitCode::from(
        smoke::EXIT_CODE.load(std::sync::atomic::Ordering::SeqCst),
    );
    #[cfg(not(feature = "integration-test"))]
    std::process::ExitCode::SUCCESS
}
