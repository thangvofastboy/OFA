//! Debugging from code tabs, through the Debug Adapter Protocol: the
//! adapter a language has installed (`debugpy` for Python, `dlv dap` for
//! Go, `lldb-dap` for Rust, C and C++) runs as its own process, spoken to
//! over its standard input and output with the language server's framing,
//! and the window drains what it sends on its tick, so a slow adapter never
//! blocks drawing. What runs comes from the project's `.vscode/launch.json`
//! when it names a supported adapter, else from the file being debugged.

mod adapters;
mod connection;
mod launch;
mod session;
mod window;

pub(crate) use adapters::commands as adapter_commands;
pub use connection::Error;
pub(crate) use session::Debugger;
pub(crate) use window::DebugKey;
