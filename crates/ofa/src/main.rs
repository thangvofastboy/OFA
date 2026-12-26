// objc 0.2's selectors expand a legacy cargo-clippy cfg in the native test adapter.
#![cfg_attr(feature = "integration-test", allow(unexpected_cfgs))]

mod about;
mod actions;
mod agent_favorites;
mod agent_message;
mod agent_notes;
mod agent_peek;
mod agent_pick;
mod agent_prompt;
mod agent_skill;
mod agents_grid;
mod app;
#[cfg(any(target_os = "macos", test))]
mod app_badge;
mod app_icon;
mod argocd;
mod assist;
mod autopilot;
mod avatars;
mod backdrop;
mod background_run;
mod bell;
mod browser;
mod bundled_fonts;
mod button_style;
mod caffeine;
mod caret;
mod chat;
mod checkpoint;
// The phone routes and the palette are wired to the catalog in later
// changes; until then only its tests use it.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the routes and the palette do not use it yet")
)]
mod claude_commands;
mod claude_session;
mod claude_status;
mod claude_swap;
mod cleanup;
mod cli;
mod close_modal;
mod code_index;
mod code_search;
mod code_view;
mod company;
mod config;
mod config_diagnostic;
mod connection;
mod constants;
mod contrast;
mod control;
mod controls;
mod copy_mode;
mod cost;
mod daemon;
mod dap;
mod databases;
mod dependencies;
mod dependencies_panel;
pub(crate) mod devcontainer;
mod devices_overview;
mod diagnostics;
mod dialog_input;
mod digest;
mod discord;
mod disks;
mod dispatch;
mod doc_outline;
mod editor;
mod endpoint;
mod error;
mod extensions;
mod fan_out;
mod find;
mod fold;
mod font_picker;
mod fonts;
mod gates;
mod git;
pub(crate) mod github;
mod grafana;
mod group_menu;
mod group_terminals;
mod guard;
mod herdr_settings;
mod host_keys;
mod housekeeping;
mod i18n;
mod icon_font_notice;
mod icons;
mod ide;
mod input;
mod integrations;
mod keymap;
mod kube;
mod ledger;
mod lenient;
mod lessons;
mod linear_key;
mod links;
mod listening_ports;
mod local_path;
mod log_window;
mod login_env;
mod lsp;
mod mcp;
mod menu;
mod menus;
mod merged_cleanup;
#[cfg(feature = "mockup")]
mod mockup;
mod motion;
mod navigation;
mod notebook;
mod notifications;
mod orchestrator;
mod osc52;
mod palette;
mod pane_layout;
mod pane_menu;
mod pane_move;
mod panel_resize;
mod personas;
mod plugin_values;
mod policy;
mod popup_style;
mod port_forward;
mod power;
mod pr_actions;
mod preferences;
mod presentation;
mod process;
mod processes;
mod progress;
mod project_files;
mod pull_request;
mod release_notes;
mod remote;
mod remote_browser;
mod reorder;
mod repo_items;
mod review;
mod routines;
mod saved_texts;
mod scrollback;
mod search_input;
mod search_scope;
mod security;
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
mod tailscale;
// `spawn`, `report` and `wait` reach the engine only through the control
// server, which is Unix-only, so a Windows build leaves them unused; some
// re-exports (`Started`) have no user outside the engine yet.
// `allow` and not `expect` for dead code: rustc keeps items under either
// alive, so a `dead_code` expectation here can never be fulfilled.
// `allow` for imports too: which ones go unused differs by platform.
// Its tests run on Unix only, so a Windows test build leaves it unused too.
#[cfg_attr(
    not(all(test, unix)),
    allow(dead_code, reason = "the control server is Unix-only"),
    allow(unused_imports, reason = "the control server is Unix-only")
)]
mod tasks;
mod teleport;
mod terminal;
mod terminal_notes;
mod terminal_painter;
mod titlebar;
mod toggles;
mod tool_tab;
mod update_panel;
mod updater;
mod usage;
mod wheel_zoom;
mod window;
mod window_state;
mod worktree;
mod worktree_banner;
mod worktree_notes;
mod worktree_scripts;

#[cfg(feature = "integration-test")]
mod performance;
#[cfg(feature = "integration-test")]
mod smoke;
#[cfg(all(test, unix))]
mod test_executable;
#[cfg(test)]
mod test_tempdir;
mod text_search;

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
