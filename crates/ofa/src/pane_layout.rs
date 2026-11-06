//! Splitting the focused pane into a fixed arrangement: two columns, two
//! rows, three columns, a 2×2 grid, or one main pane with two beside it.
//!
//! Each split is `herdr pane split` run through the endpoint's host scripts,
//! as moves are (`pane_move`), so it reaches a remote session too. The
//! steps are in order and name the slot they split, so a later step only
//! ever refers to a pane an earlier one made. Focus stays on the pane the
//! layout started from.

use crate::i18n::{tr, trk};
use crate::pane_move;
use crate::teleport::Host;
use serde::Deserialize;
use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Template {
    Columns2,
    Rows2,
    Columns3,
    Grid2x2,
    MainWithTwo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Step {
    /// The slot to split: slot 0 is the starting pane, and each step makes
    /// the next slot.
    target: usize,
    right: bool,
    /// The share the split keeps for the slot it splits.
    ratio: f32,
}

const fn step(target: usize, right: bool, ratio: f32) -> Step {
    Step {
        target,
        right,
        ratio,
    }
}

impl Template {
    /// In the order Settings shows them.
    pub(crate) const ALL: &[Self] = &[
        Self::Columns2,
        Self::Rows2,
        Self::Columns3,
        Self::Grid2x2,
        Self::MainWithTwo,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Columns2 => trk("2 columns"),
            Self::Rows2 => trk("2 rows"),
            Self::Columns3 => trk("3 columns"),
            Self::Grid2x2 => trk("2×2 grid"),
            Self::MainWithTwo => trk("Main + 2"),
        }
    }

    pub(crate) fn steps(self) -> &'static [Step] {
        const THIRD: f32 = 1. / 3.;
        const HALF: f32 = 0.5;
        const COLUMNS2: &[Step] = &[step(0, true, HALF)];
        const ROWS2: &[Step] = &[step(0, false, HALF)];
        const COLUMNS3: &[Step] = &[step(0, true, THIRD), step(1, true, HALF)];
        const GRID2X2: &[Step] = &[
            step(0, true, HALF),
            step(0, false, HALF),
            step(1, false, HALF),
        ];
        const MAIN_WITH_TWO: &[Step] = &[step(0, true, 0.6), step(1, false, HALF)];
        match self {
            Self::Columns2 => COLUMNS2,
            Self::Rows2 => ROWS2,
            Self::Columns3 => COLUMNS3,
            Self::Grid2x2 => GRID2X2,
            Self::MainWithTwo => MAIN_WITH_TWO,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Herdr did not name the pane it made")]
    Decode(#[source] serde_json::Error),
    #[error(transparent)]
    Host(#[from] pane_move::Error),
    #[error("the pane split failed")]
    Script(#[source] herdr_client::Error),
}

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Deserialize)]
struct Envelope {
    result: Split,
}

#[derive(Deserialize)]
struct Split {
    pane: Pane,
}

#[derive(Deserialize)]
struct Pane {
    pane_id: String,
}

/// A layout to build from `root`, the pane it starts in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    root: String,
    template: Template,
}

impl Request {
    pub(crate) fn new(root: String, template: Template) -> Self {
        Self { root, template }
    }

    /// Splits on `host`, one `pane split` per step. Blocking: call only on a
    /// background worker.
    pub(crate) fn run(&self, host: &Host, cancelled: &AtomicBool) -> Result<()> {
        let mut slots = vec![self.root.clone()];
        for step in self.template.steps() {
            let direction = if step.right { "right" } else { "down" };
            let ratio = format!("{:.4}", step.ratio);
            let target = slots[step.target].clone();
            let line = Host::herdr_line(&[
                "pane",
                "split",
                &target,
                "--direction",
                direction,
                "--ratio",
                &ratio,
                "--no-focus",
            ]);
            let output = host.capture(&line, cancelled).map_err(Error::Script)?;
            let made = serde_json::from_slice::<Envelope>(&output).map_err(Error::Decode)?;
            slots.push(made.result.pane.pane_id);
        }
        Ok(())
    }
}

impl crate::HerdrWindow {
    /// Builds `template` from this window's focused pane, on a worker, one
    /// layout at a time. What fails is said in the window's flash: a host the
    /// CLI cannot reach, no focused pane, or a split that stopped midway.
    pub(crate) fn start_pane_layout(&mut self, template: Template, cx: &mut gpui::Context<Self>) {
        use crate::window::Flash;
        if self.pane_layout_running {
            return;
        }
        let Some(root) = self
            .live
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.focused_pane_id.clone())
        else {
            return self.show_flash(Flash::warning(tr("Focus a pane to split first.")), cx);
        };
        let host =
            match pane_move::host_for(&self.endpoints[self.selected_endpoint].connection.target) {
                Ok(host) => host,
                Err(error) => return self.show_flash(Flash::warning(error.to_string()), cx),
            };
        self.pane_layout_running = true;
        let request = Request::new(root, template);
        let task = cx
            .background_executor()
            .spawn(async move { request.run(&host, &AtomicBool::new(false)) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.pane_layout_running = false;
                if let Err(error) = result {
                    this.show_flash(Flash::warning(error.to_string()), cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Every step splits a slot that already exists, and the layout ends with
    /// exactly the panes it names.
    #[test]
    fn steps_only_split_panes_that_already_exist() {
        for &template in Template::ALL {
            let mut slots = 1;
            for step in template.steps() {
                assert!(step.target < slots, "{template:?}");
                assert!(step.ratio > 0. && step.ratio < 1., "{template:?}");
                slots += 1;
            }
            assert_eq!(slots, template.steps().len() + 1, "{template:?}");
        }
    }

    #[test]
    fn a_split_reply_names_the_new_pane() {
        let reply = br#"{"id":"1","result":{"pane":{"pane_id":"w1-2","terminal_id":null}}}"#;
        let made = serde_json::from_slice::<Envelope>(reply).unwrap();
        assert_eq!(made.result.pane.pane_id, "w1-2");
    }
}
