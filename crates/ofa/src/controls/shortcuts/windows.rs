use crate::controls::Command;

// Preserve the existing experimental Windows bindings. Keeping this policy
// separate lets native Windows defaults evolve independently of Linux/macOS.
pub(super) fn defaults(command: Command) -> &'static [&'static str] {
    match command {
        // Windows takes Ctrl where macOS takes Cmd for this one.
        Command::AgentsGrid => &["ctrl-alt-g"],
        _ => super::macos::defaults(command),
    }
}
