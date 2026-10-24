//! Temporary directories that are private on every checkout.
//!
//! Directories and files a test creates take the process umask, and the
//! credential and installer checks refuse group-writable ancestors. A checkout
//! with a permissive umask (002 is common) would fail them, so the test
//! process narrows its umask to 077 before any test makes a path. Nothing
//! outside the test binary is affected.

use std::io;
use tempfile::TempDir;

/// A new temporary directory, mode 0700 on Unix, in a process whose umask is 077.
pub(crate) fn private_tempdir() -> io::Result<TempDir> {
    #[cfg(unix)]
    rustix::process::umask(rustix::fs::Mode::from_bits_truncate(0o077));
    tempfile::tempdir()
}
