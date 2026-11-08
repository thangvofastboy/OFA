//! A pod's terminal tab, opened through `crate::tool_tab`. The cluster is
//! read through this machine's kubectl, so a tab on a remote host, whose
//! kubectl and kubeconfig may differ, is refused.

use super::{Error, Launch};
use crate::{HerdrWindow, tool_tab::Kind};
use gpui::Context;

impl HerdrWindow {
    /// Opens `launch`'s tab in the focused workspace, or says why not.
    pub(crate) fn open_kube(&mut self, launch: &Launch, cx: &mut Context<Self>) {
        let opened = if self.selected_is_remote() {
            Err(Error::Remote.into())
        } else {
            launch.env().map_err(crate::Error::from).and_then(|env| {
                self.open_command_tab(Kind::Kubernetes, &launch.label(), env, launch.line())
            })
        };
        if let Err(error) = opened {
            self.tool_tab_failed(Kind::Kubernetes, error, cx);
        }
    }
}
