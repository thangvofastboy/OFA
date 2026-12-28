//! The first window after login tells what phones and peers did while a
//! headless OFA waited for the login.
use super::HerdrWindow;
use crate::{
    i18n::tr,
    notifications::Notice,
    remote::{Login, prelogin_summary},
};
use herdr_client::protocol::{SemanticNotification, SemanticNotificationKind};
use std::time::Instant;

impl HerdrWindow {
    /// Shows the pre-login history once, in the first window that opens
    /// after login, and empties it. A launch with a display has none.
    pub(crate) fn announce_prelogin(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(login) = cx.try_global::<Login>() else {
            return;
        };
        if login.state() != crate::remote::LoginState::LoggedIn {
            return;
        }
        let entries = login.history().take();
        let Some(body) = prelogin_summary(&entries) else {
            return;
        };
        for entry in &entries {
            tracing::info!(entry = %crate::remote::prelogin_line(entry), "Remote action before login");
        }
        let now = Instant::now();
        let notice = Notice::new(
            SemanticNotification {
                kind: SemanticNotificationKind::Custom,
                title: tr("Before you logged in").to_owned(),
                body: Some(body),
                sound: None,
                agent: None,
                workspace_id: None,
                tab_id: None,
                pane_id: None,
                position: None,
            },
            now,
        );
        if let Some(endpoint) = self.endpoints.get_mut(self.selected_endpoint) {
            endpoint.toasts.receive([notice]);
        }
        self.tick_toasts(self.menu.page.is_some() || self.toasts_hidden, now);
        cx.notify();
    }
}
