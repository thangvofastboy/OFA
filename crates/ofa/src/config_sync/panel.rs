//! The window that pushes the company files to Supabase or pulls them back.
//! Each direction first shows what it will send or replace and waits for a
//! confirmation; nothing is sent or written before that.
use super::{
    Change, Entry, Error, Remote, Result, apply_pull, fetch, local_entries, plan_pull, push,
    refuse_secrets,
};
use crate::{
    company,
    config::{FontConfig, Theme, corners},
    fonts::StyledFont,
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

#[derive(Default)]
struct PanelHandle(Option<WindowHandle<Panel>>);
impl Global for PanelHandle {}

/// Opens the window, or brings back the one already open.
pub(crate) fn open(theme: Theme, font: FontConfig, cx: &mut App) {
    cx.defer(move |cx| {
        if let Some(handle) = cx.default_global::<PanelHandle>().0
            && handle
                .update(cx, |panel, window, cx| {
                    panel.theme = theme.clone();
                    panel.font = font.clone();
                    cx.notify();
                    window.activate_window();
                })
                .is_ok()
        {
            return;
        }
        let bounds = Bounds::centered(None, size(px(520.), px(420.)), cx);
        match cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(360.), px(260.))),
                titlebar: Some(crate::titlebar::options(tr("Sync companies"))),
                app_owns_titlebar_drag: cfg!(target_os = "macos"),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Panel::new(theme, font)),
        ) {
            Ok(handle) => cx.set_global(PanelHandle(Some(handle))),
            Err(_) => tracing::error!("Unable to open the sync window"),
        }
    });
}

/// Where the window is in a sync.
enum Stage {
    Idle,
    Working(&'static str),
    ConfirmPush {
        host: String,
        entries: Vec<Entry>,
    },
    ConfirmPull {
        host: String,
        changes: Vec<Change>,
        remote: Vec<Entry>,
    },
    Done(String),
    Failed(String),
}

pub(super) struct Panel {
    font: FontConfig,
    stage: Stage,
    theme: Theme,
}

impl Panel {
    pub(super) fn new(theme: Theme, font: FontConfig) -> Self {
        Self {
            font,
            stage: Stage::Idle,
            theme,
        }
    }

    /// Runs `work` off the UI thread and shows what it returns.
    fn run<T: Send + 'static>(
        &mut self,
        label: &'static str,
        work: impl FnOnce() -> Result<T> + Send + 'static,
        show: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.stage = Stage::Working(label);
        let task = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(value) => show(this, value, cx),
                    Err(error) => this.stage = Stage::Failed(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn start_push(&mut self, cx: &mut Context<Self>) {
        self.run(
            "Reading the company files",
            || {
                let remote = Remote::from_env()?;
                let dir = company::directory().map_err(directory_error)?;
                let entries = local_entries(&dir)?;
                refuse_secrets(&entries)?;
                Ok((remote.host(), entries))
            },
            |this, (host, entries), _| this.stage = Stage::ConfirmPush { host, entries },
            cx,
        );
    }

    fn confirm_push(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.run(
            "Sending",
            move || {
                push(&Remote::from_env()?, &entries)?;
                Ok(entries.len())
            },
            |this, count, _| {
                this.stage = Stage::Done(trf("Sent {} company files.", &[&count]));
            },
            cx,
        );
    }

    fn start_pull(&mut self, cx: &mut Context<Self>) {
        self.run(
            "Reading from Supabase",
            || {
                let remote = Remote::from_env()?;
                let dir = company::directory().map_err(directory_error)?;
                let fetched = fetch(&remote)?;
                let changes = plan_pull(&local_entries(&dir).unwrap_or_default(), &fetched);
                Ok((remote.host(), changes, fetched))
            },
            |this, (host, changes, remote), _| {
                this.stage = Stage::ConfirmPull {
                    host,
                    changes,
                    remote,
                };
            },
            cx,
        );
    }

    fn confirm_pull(&mut self, remote: Vec<Entry>, cx: &mut Context<Self>) {
        self.run(
            "Writing the company files",
            move || {
                let dir = company::directory().map_err(directory_error)?;
                apply_pull(&dir, &remote)
            },
            |this, changes, cx| {
                let written = changes
                    .iter()
                    .filter(|change| !matches!(change, Change::Same(_)))
                    .count();
                this.stage = Stage::Done(trf("Wrote {} company files.", &[&written]));
                company::Companies::reload(cx);
            },
            cx,
        );
    }

    fn button(&self, id: impl Into<ElementId>, label: &str) -> Stateful<Div> {
        let theme = &self.theme;
        let active = theme.active;
        div()
            .id(id)
            .flex_none()
            .px_2()
            .py_1()
            .rounded(px(corners::CONTROL))
            .bg(rgb(theme.surface))
            .border_1()
            .border_color(rgb(theme.active))
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(active)))
            .child(label.to_owned())
    }

    fn muted(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(self.font.size - 1.))
            .text_color(rgb(self.theme.subtext()))
            .child(text.into())
    }
}

/// The company folder could not be located.
fn directory_error(error: company::Error) -> Error {
    Error::Rejected {
        slug: String::new(),
        reason: error.to_string(),
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = crate::titlebar::header(&self.theme, window, |window, _| {
            window.remove_window();
        });
        let red = self.theme.ink(0xd96b6b);
        let mut body = div()
            .id("sync-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .child(self.muted(tr(
                "Company files only: no tokens, pairing data or Herdr settings. Set OFA_SUPABASE_URL and OFA_SUPABASE_KEY in your environment; they are never saved.",
            )));
        match std::mem::replace(&mut self.stage, Stage::Idle) {
            Stage::Idle => {
                body = body.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            self.button("sync-push", tr("Push to Supabase"))
                                .on_click(cx.listener(|this, _, _, cx| this.start_push(cx))),
                        )
                        .child(
                            self.button("sync-pull", tr("Pull from Supabase"))
                                .on_click(cx.listener(|this, _, _, cx| this.start_pull(cx))),
                        ),
                );
            }
            Stage::Working(label) => {
                body = body.child(div().child(format!("{}…", tr(label))));
                self.stage = Stage::Working(label);
            }
            Stage::Done(text) => {
                body = body.child(div().child(text.clone())).child(
                    self.button("sync-again", tr("Back")).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.stage = Stage::Idle;
                            cx.notify();
                        },
                    )),
                );
                self.stage = Stage::Done(text);
            }
            Stage::Failed(text) => {
                body = body
                    .child(div().text_color(rgb(red)).child(text.clone()))
                    .child(self.button("sync-back", tr("Back")).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.stage = Stage::Idle;
                            cx.notify();
                        },
                    )));
                self.stage = Stage::Failed(text);
            }
            Stage::ConfirmPush { host, entries } => {
                body = body
                    .child(div().child(trf(
                        "Send {} company files to {}? Files there with the same name are replaced.",
                        &[&entries.len(), &host],
                    )))
                    .children(entries.iter().map(|entry| self.muted(entry.slug.clone())));
                let send = entries.clone();
                body = body.child(self.confirm_row(
                    "sync-confirm",
                    cx.listener(move |this, _, _, cx| this.confirm_push(send.clone(), cx)),
                    cx,
                ));
                self.stage = Stage::ConfirmPush { host, entries };
            }
            Stage::ConfirmPull {
                host,
                changes,
                remote,
            } => {
                let replaced = changes
                    .iter()
                    .filter(|change| matches!(change, Change::Changed(_)))
                    .count();
                body = body
                    .child(div().child(trf(
                        "Bring {} company files from {}? {} of yours will be replaced; each is first copied to a .bak file.",
                        &[&changes.len(), &host, &replaced],
                    )))
                    .children(changes.iter().map(|change| {
                        let word = match change {
                            Change::Changed(_) => tr("replaces yours"),
                            Change::New(_) => tr("new"),
                            Change::Same(_) => tr("same"),
                        };
                        self.muted(format!("{} \u{00b7} {word}", change.slug()))
                    }));
                let take = remote.clone();
                body = body.child(self.confirm_row(
                    "sync-confirm",
                    cx.listener(move |this, _, _, cx| this.confirm_pull(take.clone(), cx)),
                    cx,
                ));
                self.stage = Stage::ConfirmPull {
                    host,
                    changes,
                    remote,
                };
            }
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(self.theme.background))
            .text_color(rgb(self.theme.foreground))
            .text_font(&self.font)
            .text_size(px(self.font.size))
            .children(header)
            .child(body)
    }
}

impl Panel {
    fn confirm_row(
        &self,
        id: &'static str,
        confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .gap_2()
            .child(self.button(id, tr("Confirm")).on_click(confirm))
            .child(
                self.button("sync-cancel", tr("Cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.stage = Stage::Idle;
                        cx.notify();
                    })),
            )
    }
}
