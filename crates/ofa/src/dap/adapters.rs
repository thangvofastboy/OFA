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

/// The adapter for a launch configuration's `type`.
pub(crate) fn for_type(kind: &str) -> Option<Adapter> {
    Some(match kind {
        "python" | "debugpy" => Adapter {
            command: "python3",
            args: &["-m", "debugpy.adapter"],
            kind: "python",
        },
        "go" => Adapter {
            command: "dlv",
            args: &["dap"],
            kind: "go",
        },
        "lldb" | "lldb-dap" | "codelldb" | "cppdbg" | "rust" => Adapter {
            command: "lldb-dap",
            args: &[],
            kind: "lldb-dap",
        },
        _ => return None,
    })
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
