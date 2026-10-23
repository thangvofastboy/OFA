//! "Read Pane Summary Aloud": says the focused pane's name, its checkout's
//! folder and how many files Git reports changed. Speech runs on a worker.
use super::{Flash, HerdrWindow};
use crate::{
    git,
    i18n::tr,
    sound::voice_debrief::{self, DebriefSummary},
};
use gpui::Context;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const GIT_TIMEOUT: Duration = Duration::from_secs(10);

/// Files Git lists as changed in `checkout`, or `None` when it cannot say.
fn changed_files(checkout: &str) -> Option<usize> {
    let status = git::git(
        checkout,
        &["status", "--porcelain"],
        "count changed files",
        Instant::now() + GIT_TIMEOUT,
        &|| false,
    )
    .ok()?;
    Some(
        status
            .lines()
            .filter(|line| !line.trim().is_empty())
            .count(),
    )
}

impl HerdrWindow {
    pub(crate) fn read_pane_summary_aloud(&mut self, cx: &mut Context<Self>) {
        #[cfg(unix)]
        if crate::sound::muted() {
            self.show_flash(
                Flash::warning(tr("Sound is off: OFA_DISABLE_SOUND is set")),
                cx,
            );
            return;
        }
        let Some(pane_id) = self.focused_surface_pane().map(|pane| pane.pane_id.clone()) else {
            self.show_flash(Flash::warning(tr("There is no focused pane to read")), cx);
            return;
        };
        let task = self
            .live
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.panes.iter().find(|pane| pane.pane_id == pane_id))
            .and_then(|pane| pane.label.clone())
            .unwrap_or_else(|| tr("This pane").to_owned());
        let Some(checkout) = self.focused_checkout() else {
            self.show_flash(Flash::warning(tr("This pane has no checkout to count")), cx);
            return;
        };
        let speech = cx.background_executor().spawn(async move {
            let mut summary = DebriefSummary::new(task, &PathBuf::from(&checkout));
            summary.files_changed = changed_files(&checkout);
            voice_debrief::speak(&voice_debrief::script(&summary))
        });
        cx.spawn(async move |this, cx| {
            if let Err(error) = speech.await {
                let _ = this.update(cx, |this, cx| {
                    this.show_flash(Flash::warning(error.to_string()), cx);
                });
            }
        })
        .detach();
    }
}
