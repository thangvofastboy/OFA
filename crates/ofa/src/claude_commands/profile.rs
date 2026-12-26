//! claude-swap's `/profile`, taken from profile-swap 0.13.1
//! (`hooks/register.tsx` `SUBCOMMANDS` and `toArgv`, `swap.js` `helpText`).
//! Re-check the tables when the plugin changes.
//!
//! Switching is always `/profile swap {name}`: a bare `/profile {name}` would
//! let a name that is also a subcommand run that subcommand. Commands whose
//! arguments fall outside the word set (paths, `feat/*`, `09:00-18:00`,
//! `p1,p2`) are left to the Custom row or out entirely.
use super::*;

pub(super) const ROWS: &[Row] = rows! { Profile;
    "profile.swap", Switch, trk("Switch to a profile"), "/profile swap {name}", [profile_name("name")], Inline;
    "profile.swap_next", Switch, trk("Switch to the next profile"), "/profile swap", [], Inline;
    "profile.swap_project", Switch, trk("Switch this project to a profile"), "/profile swap {name} --project", [profile_name("name")], Inline;
    "profile.temp", Switch, trk("Switch for a while, then back"), "/profile temp {name} {time}",
        [profile_name("name"), choice("time", &["15m", "30m", "1h", "2h", "4h"])], Inline;
    "profile.untemp", Switch, trk("End the temporary switch now"), "/profile untemp", [], Inline;
    "profile.undo", Switch, trk("Switch back to the previous profile"), "/profile undo", [], Inline;
    "profile.list", Info, trk("List profiles and their quota"), "/profile list", [], Inline;
    "profile.current", Info, trk("Show the active profile"), "/profile current", [], Inline;
    "profile.usage", Info, trk("Show 5h, 7d and per-model quota"), "/profile usage", [], Inline;
    "profile.forecast", Info, trk("Forecast when quota runs out"), "/profile forecast", [], Inline;
    "profile.cooldown", Info, trk("Show quota reset times"), "/profile cooldown", [], Inline;
    "profile.history", Info, trk("Show recent account switches"), "/profile history", [], Inline;
    "profile.stats", Info, trk("Show switches per project"), "/profile stats", [], Inline;
    "profile.doctor", Info, trk("Check accounts and tokens"), "/profile doctor", [], Inline;
    "profile.verify", Info, trk("Check each token with the server"), "/profile verify", [], Inline;
    "profile.auto", Auto, trk("Show auto-switch status"), "/profile auto", [], Inline;
    "profile.auto_toggle", Auto, trk("Turn auto-switch on or off"), "/profile auto {state}", [choice("state", ON_OFF)], Inline;
    "profile.auto_threshold", Auto, trk("Set the auto-switch threshold (%)"), "/profile auto threshold {percent}",
        [number("percent", 1, 100)], Inline;
    "profile.auto_return", Auto, trk("Return to the primary profile after a reset"), "/profile auto return {state}",
        [choice("state", ON_OFF)], Inline;
    "profile.auto_confirm", Auto, trk("Ask before each automatic switch"), "/profile auto confirm {state}",
        [choice("state", ON_OFF)], Inline;
    "profile.auto_primary", Auto, trk("Set the primary profile"), "/profile auto primary {name}", [profile_name("name")], Inline;
    "profile.new", Manage, trk("Save the current login as a new profile"), "/profile new {name}", [word("name")], Inline;
    "profile.rename", Manage, trk("Rename a profile"), "/profile rename {name} {new_name}",
        [profile_name("name"), word("new_name")], Inline;
    "profile.delete", Manage, trk("Delete a profile"), "/profile delete {name}", [profile_name("name")], Inline;
    "profile.disable", Manage, trk("Leave a profile out of auto-switch"), "/profile disable {name}", [profile_name("name")], Inline;
    "profile.enable", Manage, trk("Put a profile back into auto-switch"), "/profile enable {name}", [profile_name("name")], Inline;
    "profile.disabled", Manage, trk("List profiles left out of auto-switch"), "/profile disabled", [], Inline;
    "profile.bind", Manage, trk("Bind a profile to this project"), "/profile bind {name}", [profile_name("name")], Inline;
    "profile.unbind", Manage, trk("Unbind this project's profile"), "/profile unbind", [], Inline;
    "profile.aliases", Manage, trk("List profile aliases"), "/profile aliases", [], Inline;
    "profile.tags", Manage, trk("List profile tags"), "/profile tags", [], Inline;
    "profile.repair", Manage, trk("Renew expired tokens"), "/profile repair", [], Inline;
    "profile.cleanup", Manage, trk("Find duplicate profiles and dead tokens"), "/profile cleanup", [], Inline;
    "profile.cleanup_force", Manage, trk("Remove broken profiles"), "/profile cleanup --force", [], Inline;
    "profile.dedupe", Manage, trk("Merge profiles that share one account"), "/profile dedupe --apply", [], Inline;
    "profile.settings", Settings, trk("Open claude-swap settings"), "/profile settings", [], PaneInteractive;
    "profile.notify", Settings, trk("Desktop notice on each switch"), "/profile notify {state}", [choice("state", ON_OFF)], Inline;
    "profile.statusline", Settings, trk("claude-swap status line"), "/profile statusline {mode}",
        [choice("mode", &["on", "off", "band", "line"])], Inline;
    "profile.mask", Settings, trk("Hide account emails"), "/profile mask {state}", [choice("state", ON_OFF)], Inline;
    "profile.lang", Settings, trk("claude-swap language"), "/profile lang {language}", [choice("language", &["vi", "en"])], Inline;
    "profile.web", Tools, trk("Open the claude-swap web dashboard"), "/profile web", [], HostDesktop;
    "profile.folder", Tools, trk("Open the profiles folder"), "/profile folder", [], HostDesktop;
    "profile.completion", Tools, trk("Print shell completion"), "/profile completion", [], Inline;
    "profile.help", Tools, trk("List every /profile command"), "/profile help", [], Inline;
    "profile.upgrade", Updates, trk("Update claude-swap"), "/profile upgrade", [], Inline;
    "profile.custom", Custom, trk("Type the rest of a /profile command"), "/profile {rest}", [custom()], Inline;
};

pub(super) const WORDS: Words = Words {
    // `verify` spends quota on each setup-token profile.
    confirm: &["settings set", "verify"],
    destructive: &[
        // keep-sorted start
        "agy delete",
        "agy save",
        "agy use",
        "autoupdate",
        "cleanup --force",
        "codex delete",
        "codex save",
        "codex use",
        "dedupe",
        "delete",
        "import",
        "opencode delete",
        "opencode save",
        "opencode use",
        // `share <file>` writes the file, and a bare `unschedule` clears them all.
        "share",
        "unschedule",
        "upgrade",
        // keep-sorted end
    ],
    excluded: &[
        // keep-sorted start
        "add-token",
        "api-key",
        "export",
        "export-config",
        "import-config",
        "import-enc",
        "login",
        "relogin",
        "restore",
        // `run <name> -- <command>` starts any program with the profile's token.
        "run",
        "secure",
        "sync",
        "webhook",
        // keep-sorted end
    ],
    excluded_except: &[],
    // `web` and `dashboard` print a URL that carries the dashboard's token.
    host_desktop: &["completion", "dashboard", "folder", "web"],
    idle_only: &[
        // keep-sorted start
        "auto check",
        "autoupdate",
        "swap",
        "temp",
        "undo",
        "untemp",
        "upgrade",
        // keep-sorted end
    ],
    other_word_switches: true,
    prose: &[],
    // `SUBCOMMANDS`, plus `import`, which `toArgv` reads before it.
    subcommands: &[
        // keep-sorted start
        "add-token",
        "affinities",
        "affinity",
        "agy",
        "alias",
        "aliases",
        "api-key",
        "auto",
        "autoupdate",
        "balance",
        "bind",
        "bind-branch",
        "branch-bindings",
        "budget",
        "cleanup",
        "codex",
        "completion",
        "cooldown",
        "cost",
        "current",
        "dashboard",
        "dedupe",
        "delete",
        "disable",
        "disabled",
        "doctor",
        "enable",
        "export",
        "export-config",
        "folder",
        "forecast",
        "help",
        "history",
        "import",
        "import-config",
        "import-enc",
        "lang",
        "language",
        "list",
        "login",
        "mask",
        "new",
        "note",
        "notify",
        "opencode",
        "overview",
        "panel",
        "pick",
        "prompt",
        "relogin",
        "rename",
        "repair",
        "restore",
        "run",
        "save",
        "schedule",
        "secure",
        "settings",
        "share",
        "stats",
        "statusline",
        "swap",
        "sync",
        "tag",
        "tags",
        "temp",
        "unaffinity",
        "unalias",
        "unbind",
        "unbind-branch",
        "undo",
        "unschedule",
        "untag",
        "untemp",
        "upgrade",
        "usage",
        "verify",
        "version",
        "web",
        "webhook",
        // keep-sorted end
    ],
};
