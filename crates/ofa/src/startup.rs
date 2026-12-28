//! Startup failures: the headless launch, the boot-time bind wait, the
//! window-mode switch and autostart, nested under one root `Startup` variant.

mod error;

pub(crate) use error::Error;

/// Set while no user is at a display (`ofa --headless`, native test modes):
/// nothing then starts an update or opens a dialog on its own.
pub(crate) struct Unattended;

impl gpui::Global for Unattended {}
