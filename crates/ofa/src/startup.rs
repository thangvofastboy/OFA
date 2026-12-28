//! Startup failures: the headless launch, the boot-time bind wait, the
//! window-mode switch and autostart, nested under one root `Startup` variant.

mod error;

pub(crate) use error::Error;
