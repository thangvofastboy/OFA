//! terminal-polish's `/mods`, taken from claude-mods/terminal-polish 0.28.0
//! (`hooks/register.tsx`: the `command.run` switch, `helpText`, and the
//! `SETTING_INFO` keys its default branch toggles). Re-check the tables when
//! the plugin changes.
//!
//! `check <command>` stores a shell command the plugin runs later, so `check`
//! is excluded except as `check run` and `check off`.
use super::*;

pub(super) const ROWS: &[Row] = rows! { Mods;
    "mods.sessions", Panels, trk("Claude sessions on this machine"), "/mods sessions", [], PaneInteractive;
    "mods.dash", Panels, trk("Activity board"), "/mods dash", [], PaneInteractive;
    "mods.monitor", Panels, trk("AI monitor"), "/mods monitor", [], PaneInteractive;
    "mods.prompts", Panels, trk("Quick prompts"), "/mods prompts", [], PaneInteractive;
    "mods.context", Panels, trk("What fills the context"), "/mods context", [], PaneInteractive;
    "mods.accounts", Panels, trk("Claude accounts board"), "/mods accounts", [], PaneInteractive;
    "mods.accounts_swap", Panels, trk("Switch to a Claude account"), "/mods accounts {name}", [profile_name("name")], Inline;
    "mods.stats", Info, trk("Cost, turns and time over 7 days"), "/mods stats", [], Inline;
    "mods.quota", Info, trk("5h and 7d use and reset times"), "/mods quota", [], Inline;
    "mods.standup", Info, trk("Standup summary, copied"), "/mods standup", [], Inline;
    "mods.replay", Info, trk("Replay the last turn's edits"), "/mods replay", [], Inline;
    "mods.turns", Info, trk("Draft commits per turn"), "/mods turns", [], Inline;
    "mods.checkpoints", Info, trk("List file checkpoints"), "/mods checkpoints", [], Inline;
    "mods.changelog", Info, trk("Today's changelog from commits"), "/mods changelog", [], Inline;
    "mods.changelog_write", Info, trk("Write today's changelog to CHANGELOG.md"), "/mods changelog write", [], Inline;
    "mods.find", Notes, trk("Find in this conversation"), "/mods find {text}", [prose("text")], Inline;
    "mods.todo", Notes, trk("Project TODO board"), "/mods todo", [], PaneInteractive;
    "mods.todo_add", Notes, trk("Add a TODO"), "/mods todo {text}", [prose("text")], PaneInteractive;
    "mods.note", Notes, trk("Project notes"), "/mods note", [], PaneInteractive;
    "mods.note_add", Notes, trk("Add a note"), "/mods note {text}", [prose("text")], PaneInteractive;
    "mods.pin", Notes, trk("Pin the last answer to notes"), "/mods pin", [], Inline;
    "mods.rules", Notes, trk("Project rules"), "/mods rules", [], Inline;
    "mods.rule_add", Notes, trk("Add a project rule"), "/mods rule {text}", [prose("text")], Inline;
    "mods.unrule", Notes, trk("Remove a project rule"), "/mods unrule {number}", [number("number", 1, 999)], Inline;
    "mods.clear", Tools, trk("Clear the prompt box"), "/mods clear", [], Inline;
    "mods.commit", Tools, trk("Draft a commit message"), "/mods commit", [], PaneInteractive;
    "mods.pr", Tools, trk("Draft a pull request description"), "/mods pr", [], Inline;
    "mods.export", Tools, trk("Export the conversation to Markdown"), "/mods export", [], Inline;
    "mods.timer", Tools, trk("Set a timer (minutes)"), "/mods timer {minutes}", [number("minutes", 1, 1440)], Inline;
    "mods.timer_off", Tools, trk("Cancel the timer"), "/mods timer", [], Inline;
    "mods.budget", Tools, trk("Set a daily spending limit ($)"), "/mods budget {dollars}", [number("dollars", 1, 1000)], Inline;
    "mods.budget_off", Tools, trk("Remove the daily spending limit"), "/mods budget off", [], Inline;
    "mods.undo", Tools, trk("Undo Claude's last file edit"), "/mods undo", [], Inline;
    "mods.copy", Tools, trk("Copy the last code block"), "/mods copy", [], HostDesktop;
    "mods.sel", Tools, trk("Act on the selected text"), "/mods sel", [], HostDesktop;
    "mods.vui", Tools, trk("A joke for today"), "/mods vui", [], Inline;
    "mods.settings", Settings, trk("Open terminal-polish settings"), "/mods settings", [], PaneInteractive;
    "mods.theme", Settings, trk("Colour theme"), "/mods theme {theme}", [choice("theme", THEMES)], Inline;
    "mods.web", Settings, trk("Open the settings page in a browser"), "/mods web", [], HostDesktop;
    "mods.version", Updates, trk("Version and latest tag"), "/mods version", [], Inline;
    "mods.update", Updates, trk("Update terminal-polish"), "/mods update", [], Inline;
    "mods.custom", Custom, trk("Type the rest of a /mods command"), "/mods {rest}", [custom()], Inline;
};

/// `THEMES`' keys, in the plugin's order.
const THEMES: &[&str] = &[
    "auto",
    "catppuccin",
    "tokyonight",
    "dracula",
    "nord",
    "gruvbox",
    "navy",
    "midnight",
    "abyss",
    "nightowl",
    "cobalt",
    "rosepine",
    "kanagawa",
    "thaicuc",
    "tutien",
    "linhson",
    "tinhha",
];

pub(super) const WORDS: Words = Words {
    // `rule` adds its text to the system prompt; `note` and `todo` keep
    // theirs: each shows the text before it is kept. Bare `note` and `todo`
    // only open their board.
    confirm: &[
        // keep-sorted start
        "branchlock",
        "budget off",
        "guard",
        "handoff",
        "note *",
        "rule",
        "secrets",
        "todo *",
        "unrule",
        // keep-sorted end
    ],
    destructive: &[
        // keep-sorted start
        "changelog write",
        "undo",
        "update",
        // keep-sorted end
    ],
    excluded: &[],
    excluded_except: &[("check", &["run", "off"])],
    // `standup` and `changelog` copy their text to the host's clipboard.
    host_desktop: &["changelog", "copy", "sel", "standup", "web"],
    // `WAIT_TURN`: these edit files, reload plugins or switch the account.
    idle_only: &["account", "accounts", "undo", "update"],
    other_word_switches: false,
    prose: &["find", "note", "rule", "todo"],
    // The `command.run` cases and the `SETTING_INFO` keys.
    subcommands: &[
        // keep-sorted start
        "abbrev",
        "account",
        "accounts",
        "anim",
        "asknotify",
        "autocheck",
        "autocompact",
        "automodel",
        "autoupdate",
        "badges",
        "band",
        "blast",
        "branchlock",
        "budget",
        "cards",
        "changelog",
        "check",
        "checkpoints",
        "clear",
        "collapse",
        "commit",
        "compact",
        "compactplus",
        "confetti",
        "context",
        "copy",
        "crew",
        "crewcards",
        "ctxwarn",
        "dash",
        "decor",
        "export",
        "fileicons",
        "find",
        "format",
        "frame",
        "fun",
        "gradient",
        "guard",
        "handoff",
        "heatmap",
        "help",
        "history",
        "hovercards",
        "images",
        "journal",
        "meters",
        "monitor",
        "msgactions",
        "note",
        "notes",
        "notices",
        "notify",
        "pin",
        "powerline",
        "pr",
        "prci",
        "promptlint",
        "prompts",
        "quiet",
        "quota",
        "quotaalert",
        "relatedtest",
        "replay",
        "rule",
        "rules",
        "save",
        "secrets",
        "sel",
        "sessions",
        "settings",
        "shadow",
        "sound",
        "splash",
        "splashhide",
        "standup",
        "statecolor",
        "stats",
        "testfail",
        "theme",
        "timer",
        "tldr",
        "todo",
        "todos",
        "tools",
        "turns",
        "undo",
        "unrule",
        "update",
        "version",
        "voice",
        "vui",
        "weather",
        "web",
        // keep-sorted end
    ],
};
