//! The debug adapters OFA knows, by the `type` a launch configuration
//! names, and the program each runs. Nothing is installed: an adapter that
//! is not on the login shell's PATH fails to start and says so.

/// An adapter to start: its program and arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Adapter {
    pub(crate) command: &'static str,
    pub(crate) args: &'static [&'static str],
    /// The `type` launch requests are made with.
    pub(crate) kind: &'static str,
}

/// Each adapter, after the launch configuration `type`s that pick it.
const ADAPTERS: &[(&[&str], Adapter)] = &[
    (
        &["debugpy", "python"],
        Adapter {
            command: "python3",
            args: &["-m", "debugpy.adapter"],
            kind: "python",
        },
    ),
    (
        &["go"],
        Adapter {
            command: "dlv",
            args: &["dap"],
            kind: "go",
        },
    ),
    (
        &["codelldb", "cppdbg", "lldb", "lldb-dap", "rust"],
        Adapter {
            command: "lldb-dap",
            args: &[],
            kind: "lldb-dap",
        },
    ),
];

/// The adapter for a launch configuration's `type`.
pub(crate) fn for_type(kind: &str) -> Option<Adapter> {
    ADAPTERS
        .iter()
        .find(|(types, _)| types.contains(&kind))
        .map(|(_, adapter)| adapter.clone())
}

/// Every adapter's program and arguments, for telling OFA's own tools
/// apart from the user's processes.
pub(crate) fn commands() -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
    ADAPTERS
        .iter()
        .map(|(_, adapter)| (adapter.command, adapter.args))
}

/// The `type` a file is debugged with when the project names none.
pub(crate) fn type_of(path: &std::path::Path) -> Option<&'static str> {
    Some(match path.extension()?.to_str()? {
        "py" => "python",
        "go" => "go",
        "rs" | "c" | "cc" | "cpp" | "cxx" | "m" | "swift" | "zig" => "lldb",
        _ => return None,
    })
}
