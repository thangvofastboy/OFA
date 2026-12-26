//! Shared definitions for the macOS native and Linux in-window menu bars.
//! Every item dispatches the same action the palette and the keymap use.

pub(crate) mod in_window;

use crate::i18n::trk;
use crate::{
    CheckForUpdates, Quit, RunCommand, ShowLogs, ShowUserGuide,
    actions::{Copy, Cut, Paste, SelectAll, SetLayout},
    config::{Layout, LayoutMode},
    controls::Command,
};
#[cfg(target_os = "macos")]
use crate::{Hide, HideOthers, Minimize, ShowAll};
#[cfg(feature = "qa-menu")]
use crate::{
    PlaySound, ShowHerdrNotDetected, ShowUpdatePreview,
    actions::{
        RingBellPreview, ShowToastPreview, ShowUpdateDownloadPreview, ShowUpdateHomebrewPreview,
    },
};
use gpui::{App, Menu, MenuItem, OsAction, SharedString};
#[cfg(feature = "qa-menu")]
use herdr_client::protocol::SemanticNotificationKind;

/// Only headings are needed while the Linux menus are closed. The names
/// are English, as built; [`display`] shows them.
struct Headings(Vec<(SharedString, bool)>);
impl gpui::Global for Headings {}

/// Installs the menu bar, checking the layout the latest config picked.
pub(crate) fn install(cx: &mut App) {
    let layout = cx
        .try_global::<crate::app::InitialAppearance>()
        .map_or_else(Layout::default, |appearance| appearance.config.layout);
    let menus = menus(layout);
    cx.set_global(Headings(
        menus
            .iter()
            .map(|menu| (menu.name.clone(), menu.disabled))
            .collect(),
    ));
    cx.set_menus(menus.into_iter().map(localize).collect::<Vec<_>>());
}

/// The icon a menu row shows beside `action`'s name: the command's own for
/// the commands the palette and keymap run, else the edit and app actions'
/// that have a fitting one.
pub(crate) fn action_icon(action: &dyn gpui::Action) -> Option<&'static str> {
    let any = action.as_any();
    if let Some(run) = any.downcast_ref::<RunCommand>() {
        return run.command.icon();
    }
    if any.is::<Copy>() {
        Some("icons/copy.svg")
    } else if any.is::<ShowLogs>() {
        Some("icons/terminal.svg")
    } else if any.is::<ShowUserGuide>() {
        Some("icons/note.svg")
    } else if any.is::<CheckForUpdates>() {
        Some("icons/refresh.svg")
    } else if any.is::<Quit>() {
        Some("icons/x.svg")
    } else {
        None
    }
}

/// A menu label in the current language. The tree is built with English
/// names, which double as the in-window menu's selectors, and translated
/// only where it is shown.
pub(crate) fn display(name: &str) -> SharedString {
    crate::i18n::tr_str(name)
        .map_or_else(|| SharedString::from(name.to_owned()), SharedString::from)
}

/// The native menu bar has no separate selectors, so it takes the
/// translated names directly.
fn localize(menu: Menu) -> Menu {
    Menu {
        name: display(&menu.name),
        disabled: menu.disabled,
        items: menu
            .items
            .into_iter()
            .map(|item| match item {
                MenuItem::Submenu(menu) => MenuItem::Submenu(localize(menu)),
                MenuItem::Action {
                    name,
                    action,
                    os_action,
                    checked,
                    disabled,
                } => MenuItem::Action {
                    name: display(&name),
                    action,
                    os_action,
                    checked,
                    disabled,
                },
                other => other,
            })
            .collect(),
    }
}

/// View > Layout: Classic, at the density and row shape in use (Settings
/// sets those), the layouts with a design of their own, then Devices, which
/// lists agents by device; the one in use checked.
fn layout_menu(current: LayoutMode) -> MenuItem {
    let items = LayoutMode::choices(current)
        .into_iter()
        .flat_map(move |mode| {
            let group = (mode == LayoutMode::Devices).then(MenuItem::separator);
            group
                .into_iter()
                .chain([MenuItem::action(mode.choice_label(), SetLayout { mode })
                    .checked(mode.same_choice(current))])
        });
    MenuItem::submenu(Menu::new(trk("Layout")).items(items))
}

/// The menu bar, with `layout`'s mode checked under View > Layout.
pub(crate) fn menus(layout: Layout) -> Vec<Menu> {
    vec![
        Menu {
            name: crate::constants::WINDOW_TITLE.into(),
            disabled: false,
            items: vec![
                MenuItem::action(
                    trk("About OFA"),
                    RunCommand {
                        command: Command::About,
                    },
                ),
                MenuItem::separator(),
                MenuItem::action(
                    trk("Command Palette"),
                    RunCommand {
                        command: Command::Palette,
                    },
                ),
                MenuItem::action(
                    trk("Settings"),
                    RunCommand {
                        command: Command::Settings,
                    },
                ),
                MenuItem::action(
                    trk("Keyboard Shortcuts"),
                    RunCommand {
                        command: Command::Keybinds,
                    },
                ),
                MenuItem::action(trk("Check for Updates..."), CheckForUpdates),
                // macOS reserves Hide for every app; without these items
                // Cmd-H has no key equivalent and does nothing.
                #[cfg(target_os = "macos")]
                MenuItem::separator(),
                #[cfg(target_os = "macos")]
                MenuItem::action(trk("Hide OFA"), Hide),
                #[cfg(target_os = "macos")]
                MenuItem::action(trk("Hide Others"), HideOthers),
                #[cfg(target_os = "macos")]
                MenuItem::action(trk("Show All"), ShowAll),
                MenuItem::separator(),
                MenuItem::action(trk("Quit OFA"), Quit),
            ],
        },
        Menu {
            name: trk("File").into(),
            disabled: false,
            items: vec![
                MenuItem::action(
                    trk("New Workspace"),
                    RunCommand {
                        command: Command::Workspace,
                    },
                ),
                MenuItem::action(
                    trk("New Worktree..."),
                    RunCommand {
                        command: Command::NewWorktree,
                    },
                ),
                MenuItem::action(
                    trk("New Tab"),
                    RunCommand {
                        command: Command::Tab,
                    },
                ),
                MenuItem::action(
                    trk("Go To"),
                    RunCommand {
                        command: Command::WorkspacePicker,
                    },
                ),
                MenuItem::action(
                    trk("Go to Symbol..."),
                    RunCommand {
                        command: Command::GoToSymbol,
                    },
                ),
                MenuItem::action(
                    trk("Go to File..."),
                    RunCommand {
                        command: Command::GoToFile,
                    },
                ),
                MenuItem::action(
                    trk("Find in Files..."),
                    RunCommand {
                        command: Command::FindInFiles,
                    },
                ),
                MenuItem::separator(),
                MenuItem::action(
                    trk("Close Pane..."),
                    RunCommand {
                        command: Command::ClosePane,
                    },
                ),
                MenuItem::action(
                    trk("Close Tab..."),
                    RunCommand {
                        command: Command::CloseTab,
                    },
                ),
                MenuItem::action(
                    trk("Reopen Closed Tab"),
                    RunCommand {
                        command: Command::ReopenClosedTab,
                    },
                ),
            ],
        },
        // OS actions also route these items to native text fields, such as
        // the file panels, the way every macOS app's Edit menu does.
        Menu {
            name: trk("Edit").into(),
            disabled: false,
            items: vec![
                MenuItem::os_action(trk("Cut"), Cut, OsAction::Cut),
                MenuItem::os_action(trk("Copy"), Copy, OsAction::Copy),
                MenuItem::os_action(trk("Paste"), Paste, OsAction::Paste),
                MenuItem::separator(),
                MenuItem::os_action(trk("Select All"), SelectAll, OsAction::SelectAll),
            ],
        },
        Menu {
            name: trk("View").into(),
            disabled: false,
            items: vec![
                MenuItem::action(
                    trk("Increase Font Size"),
                    RunCommand {
                        command: Command::IncreaseFontSize,
                    },
                ),
                MenuItem::action(
                    trk("Decrease Font Size"),
                    RunCommand {
                        command: Command::DecreaseFontSize,
                    },
                ),
                MenuItem::separator(),
                MenuItem::action(
                    trk("Reset Font Size"),
                    RunCommand {
                        command: Command::ResetFontSize,
                    },
                ),
                MenuItem::separator(),
                layout_menu(layout.mode),
                MenuItem::action(
                    trk("Devices Overview"),
                    RunCommand {
                        command: Command::DevicesOverview,
                    },
                ),
                MenuItem::action(
                    trk("Agents Grid"),
                    RunCommand {
                        command: Command::AgentsGrid,
                    },
                ),
                MenuItem::action(
                    trk("App Processes"),
                    RunCommand {
                        command: Command::AppProcesses,
                    },
                ),
                MenuItem::separator(),
                MenuItem::action(
                    trk("Toggle Full Screen"),
                    RunCommand {
                        command: Command::ToggleFullScreen,
                    },
                ),
                MenuItem::action(
                    trk("Toggle Zen Mode"),
                    RunCommand {
                        command: Command::ToggleZenMode,
                    },
                ),
                MenuItem::action(
                    trk("Toggle IDE Mode"),
                    RunCommand {
                        command: Command::ToggleIdeMode,
                    },
                ),
                MenuItem::action(
                    trk("Toggle Explorer"),
                    RunCommand {
                        command: Command::ToggleExplorer,
                    },
                ),
                MenuItem::action(
                    trk("Switch Interface (Terminal / Chat / IDE)"),
                    RunCommand {
                        command: Command::ToggleInterface,
                    },
                ),
            ],
        },
        Menu {
            name: trk("Terminal").into(),
            disabled: false,
            items: vec![
                MenuItem::action(
                    trk("Split Vertically (Right)"),
                    RunCommand {
                        command: Command::SplitRight,
                    },
                ),
                MenuItem::action(
                    trk("Split Horizontally (Down)"),
                    RunCommand {
                        command: Command::SplitDown,
                    },
                ),
                MenuItem::separator(),
                MenuItem::action(
                    trk("Next Tab"),
                    RunCommand {
                        command: Command::NextTab,
                    },
                ),
                MenuItem::action(
                    trk("Previous Tab"),
                    RunCommand {
                        command: Command::PreviousTab,
                    },
                ),
                MenuItem::action(
                    trk("Back"),
                    RunCommand {
                        command: Command::Back,
                    },
                ),
                MenuItem::action(
                    trk("Forward"),
                    RunCommand {
                        command: Command::Forward,
                    },
                ),
                MenuItem::action(
                    trk("Toggle Pane Zoom"),
                    RunCommand {
                        command: Command::Zoom,
                    },
                ),
                MenuItem::action(
                    trk("Clear Pane"),
                    RunCommand {
                        command: Command::ClearPane,
                    },
                ),
                MenuItem::action(
                    trk("Find"),
                    RunCommand {
                        command: Command::Find,
                    },
                ),
                MenuItem::action(
                    trk("Find Next"),
                    RunCommand {
                        command: Command::FindNext,
                    },
                ),
                MenuItem::action(
                    trk("Find Previous"),
                    RunCommand {
                        command: Command::FindPrevious,
                    },
                ),
                MenuItem::action(
                    trk("Copy Mode"),
                    RunCommand {
                        command: Command::CopyMode,
                    },
                ),
                MenuItem::action(
                    trk("Open Scrollback in Editor"),
                    RunCommand {
                        command: Command::EditScrollback,
                    },
                ),
                MenuItem::action(
                    trk("Open Notification Target"),
                    RunCommand {
                        command: Command::OpenNotificationTarget,
                    },
                ),
                MenuItem::action(
                    trk("Toggle Sidebar"),
                    RunCommand {
                        command: Command::ToggleSidebar,
                    },
                ),
                MenuItem::action(
                    trk("Toggle Status Bar"),
                    RunCommand {
                        command: Command::ToggleStatusBar,
                    },
                ),
                MenuItem::separator(),
                MenuItem::action(
                    trk("Reconnect"),
                    RunCommand {
                        command: Command::Reconnect,
                    },
                ),
            ],
        },
        Menu {
            name: trk("Window").into(),
            disabled: false,
            items: vec![
                // Without this item Cmd-M has no key equivalent and does
                // nothing; the pane zoom above is unrelated to the window.
                #[cfg(target_os = "macos")]
                MenuItem::action(trk("Minimize"), Minimize),
                #[cfg(target_os = "macos")]
                MenuItem::separator(),
                MenuItem::action(
                    trk("New Window"),
                    RunCommand {
                        command: Command::NewWindow,
                    },
                ),
                MenuItem::action(
                    trk("Cycle Through Windows"),
                    RunCommand {
                        command: Command::CycleWindows,
                    },
                ),
                MenuItem::action(
                    trk("Close Window"),
                    RunCommand {
                        command: Command::CloseWindow,
                    },
                ),
                MenuItem::separator(),
                MenuItem::action(trk("Logs"), ShowLogs),
                MenuItem::action(trk("User Guide"), ShowUserGuide),
            ],
        },
        #[cfg(feature = "qa-menu")]
        Menu {
            name: "QA".into(),
            disabled: false,
            items: vec![
                MenuItem::action("Show herdr non-detected modal", ShowHerdrNotDetected),
                MenuItem::action("Show app update available", ShowUpdatePreview),
                MenuItem::action(
                    "Show update download progress (50%)",
                    ShowUpdateDownloadPreview,
                ),
                MenuItem::action("Show Homebrew update progress", ShowUpdateHomebrewPreview),
                MenuItem::action("Play Sound", PlaySound),
                MenuItem::action("Ring Bell in 3 Seconds", RingBellPreview),
                #[cfg(target_os = "macos")]
                MenuItem::action(
                    "Enable badge",
                    crate::actions::SetBadgePreview { enabled: true },
                ),
                #[cfg(target_os = "macos")]
                MenuItem::action(
                    "Disable badge preview",
                    crate::actions::SetBadgePreview { enabled: false },
                ),
                MenuItem::separator(),
                MenuItem::action(
                    "Show NeedsAttention toast",
                    ShowToastPreview {
                        kind: SemanticNotificationKind::NeedsAttention,
                    },
                ),
                MenuItem::action(
                    "Show Finished toast",
                    ShowToastPreview {
                        kind: SemanticNotificationKind::Finished,
                    },
                ),
                MenuItem::action(
                    "Show UpdateInstalled toast",
                    ShowToastPreview {
                        kind: SemanticNotificationKind::UpdateInstalled,
                    },
                ),
                MenuItem::action(
                    "Show Custom toast",
                    ShowToastPreview {
                        kind: SemanticNotificationKind::Custom,
                    },
                ),
                MenuItem::separator(),
                MenuItem::action(
                    "Send notification in 3 seconds",
                    crate::actions::ShowSystemNotificationPreview,
                ),
            ],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
