//! The icon each command shows beside its name, in the menus and the
//! palette. Icons come from the bundled codicon and octicon set only, so
//! every one has the same stroke and size; a command with no fitting icon
//! shows none rather than a near miss, and keeps its row aligned.
use super::Command;

impl Command {
    /// The bundled SVG beside the command's name, if one fits it.
    pub(crate) fn icon(self) -> Option<&'static str> {
        Some(match self {
            Self::AgentsGrid => "icons/agent-generic.svg",
            Self::AnnotateSelection
            | Self::EditScrollback
            | Self::RenamePane
            | Self::RenameTab
            | Self::RenameWorkspace => "icons/pencil.svg",
            Self::AppProcesses => "icons/pulse.svg",
            Self::Back
            | Self::MoveTabPrevious
            | Self::PreviousAgent
            | Self::PreviousTab
            | Self::PreviousWorkspace => "icons/arrow-left.svg",
            Self::ClosePane | Self::CloseTab | Self::CloseWindow | Self::CloseWorkspace => {
                "icons/close.svg"
            }
            Self::CopyMode => "icons/copy.svg",
            Self::CycleWindows | Self::NewWindow => "icons/window-restore.svg",
            Self::Detach | Self::InstallBrowserSkill => "icons/plug.svg",
            Self::DevicesOverview => "icons/devices.svg",
            Self::EditWorktreeNote | Self::WorktreeNotes => "icons/note.svg",
            Self::Find
            | Self::FindInFiles
            | Self::FindNext
            | Self::FindPrevious
            | Self::Palette
            | Self::ResumePalette => "icons/search.svg",
            Self::Forward
            | Self::MoveTabNext
            | Self::NextAgent
            | Self::NextTab
            | Self::NextWorkspace => "icons/arrow-right.svg",
            Self::GoToFile => "icons/file.svg",
            Self::ToggleExplorer => "icons/folder-open.svg",
            Self::GoToSymbol | Self::ToggleIdeMode => "icons/code.svg",
            Self::ToggleInterface => "icons/window-restore.svg",
            Self::Keybinds => "icons/keyboard.svg",
            Self::Logs => "icons/terminal.svg",
            Self::NewBrowserTab => "icons/globe.svg",
            Self::NewWorktree | Self::OpenWorktree => "icons/git-branch.svg",
            Self::OpenNotificationTarget => "icons/bell.svg",
            Self::OpenOrchestrator => "icons/chart.svg",
            Self::AssignTask => "icons/play.svg",
            Self::Quit => "icons/x.svg",
            Self::Reconnect | Self::ReloadConfig | Self::ReopenClosedTab => "icons/refresh.svg",
            Self::RemoveWorktree => "icons/trash.svg",
            Self::Sessions => "icons/sessions.svg",
            Self::Settings => "icons/settings.svg",
            Self::SplitDown | Self::SplitEditor | Self::SplitRight => "icons/split.svg",
            Self::Tab => "icons/plus.svg",
            Self::Themes => "icons/theme.svg",
            Self::ToggleFullScreen | Self::ToggleZenMode => "icons/window-maximize.svg",
            Self::ToggleSidebar => "icons/panel-left.svg",
            Self::ToggleStatusBar => "icons/status-bar.svg",
            Self::Workspace | Self::WorkspacePicker => "icons/folder-open.svg",
            Self::Zoom => "icons/zoom.svg",
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests;
