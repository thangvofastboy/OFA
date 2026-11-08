//! The Kubernetes tab: a namespace's pods through `crate::kube`, with a
//! context and a namespace to choose. Every read runs on a worker and is
//! fenced by a counter, so an older answer never replaces a newer one. The
//! pods are read again every few seconds while the tab is shown and the app
//! is in front. A pod's logs, shell or description open in a terminal tab,
//! which the window makes.

use super::{
    Event, OrchestratorView,
    look::{GREEN, RED, YELLOW, age},
    rows::Tab,
};
use crate::{
    i18n::{tr, trf},
    kube::{self, Action, Health, Launch, Pod},
};
use gpui::{prelude::*, *};
use std::time::Duration;

/// How often the pods are read again while the tab is shown.
const REFRESH: Duration = Duration::from_secs(10);

/// Which list the header has open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Context,
    Namespace,
}

/// What the tab knows of the cluster.
#[derive(Default)]
pub(super) struct Kube {
    pub(super) contexts: Vec<String>,
    pub(super) context: Option<String>,
    pub(super) namespaces: Vec<String>,
    pub(super) namespace: Option<String>,
    pub(super) pods: Vec<Pod>,
    /// Pods were left out, by the row limit or the output cap.
    pub(super) cut: bool,
    pub(super) error: Option<String>,
    pub(super) loading: bool,
    /// Counts reads, so an answer to an older one is dropped.
    pub(super) asked: u64,
    pub(super) picking: Option<Pick>,
    /// The contexts have been read once; the tab reads them on first show.
    pub(super) started: bool,
    pub(super) refresh: Option<Task<()>>,
}

impl OrchestratorView {
    /// Reads the contexts the first time the tab shows, and keeps the pods
    /// fresh while it is shown.
    pub(super) fn ensure_kubernetes(&mut self, cx: &mut Context<Self>) {
        if !self.kubernetes.started {
            self.kubernetes.started = true;
            self.read_contexts(cx);
        }
        if self.kubernetes.refresh.is_none() {
            self.kubernetes.refresh = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(REFRESH).await;
                    let read = this.update(cx, |this, cx| {
                        // Selected is not enough: a closed drawer keeps its view.
                        let shown = this.tab == Tab::Kubernetes
                            && this.tab.shown(&this.right_bar)
                            && this.visible
                            && crate::power::foreground();
                        if shown {
                            this.refresh_kubernetes(cx);
                        }
                    });
                    if read.is_err() {
                        return;
                    }
                }
            }));
        }
    }

    /// The pods listed, for the tab's count.
    pub(super) fn kubernetes_count(&self) -> usize {
        self.kubernetes.pods.len()
    }

    /// Starts a read, returning its number.
    pub(super) fn kube_ask(&mut self, cx: &mut Context<Self>) -> u64 {
        self.kubernetes.asked = self.kubernetes.asked.wrapping_add(1);
        self.kubernetes.loading = true;
        cx.notify();
        self.kubernetes.asked
    }

    /// Ends read `asked`, if it is still the latest, with `apply`.
    pub(super) fn kube_answer(
        &mut self,
        asked: u64,
        result: kube::Result<impl FnOnce(&mut Kube)>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.kubernetes.asked != asked {
            return false;
        }
        self.kubernetes.loading = false;
        match result {
            Ok(apply) => {
                self.kubernetes.error = None;
                apply(&mut self.kubernetes);
            }
            Err(error) => self.kubernetes.error = Some(error.to_string()),
        }
        cx.notify();
        true
    }

    fn read_contexts(&mut self, cx: &mut Context<Self>) {
        let asked = self.kube_ask(cx);
        let task = cx.background_executor().spawn(async move {
            Ok::<_, kube::Error>((kube::contexts()?, kube::current_context()?))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let read = result.map(|(contexts, current)| {
                    move |kube: &mut Kube| {
                        kube.context = current
                            .filter(|current| contexts.contains(current))
                            .or_else(|| contexts.first().cloned());
                        kube.contexts = contexts;
                    }
                });
                if this.kube_answer(asked, read, cx) && this.kubernetes.context.is_some() {
                    this.read_namespaces(cx);
                }
            });
        })
        .detach();
    }

    fn read_namespaces(&mut self, cx: &mut Context<Self>) {
        let Some(context) = self.kubernetes.context.clone() else {
            return;
        };
        let asked = self.kube_ask(cx);
        let task = cx
            .background_executor()
            .spawn(async move { kube::namespaces(&context) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let read = result.map(|namespaces| {
                    move |kube: &mut Kube| {
                        // Keep the namespace chosen when this context has it.
                        let kept = kube.namespace.take().filter(|ns| namespaces.contains(ns));
                        kube.namespace = kept
                            .or_else(|| namespaces.iter().find(|ns| *ns == "default").cloned())
                            .or_else(|| namespaces.first().cloned());
                        kube.namespaces = namespaces;
                    }
                });
                if this.kube_answer(asked, read, cx) {
                    this.read_pods(cx);
                }
            });
        })
        .detach();
    }

    fn read_pods(&mut self, cx: &mut Context<Self>) {
        let (Some(context), Some(namespace)) = (
            self.kubernetes.context.clone(),
            self.kubernetes.namespace.clone(),
        ) else {
            return;
        };
        let asked = self.kube_ask(cx);
        let task = cx
            .background_executor()
            .spawn(async move { kube::pods(&context, &namespace) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let read = result.map(|(pods, cut)| {
                    move |kube: &mut Kube| {
                        kube.pods = pods;
                        kube.cut = cut;
                    }
                });
                this.kube_answer(asked, read, cx);
            });
        })
        .detach();
    }

    fn choose_context(&mut self, context: String, cx: &mut Context<Self>) {
        self.kubernetes.picking = None;
        self.kubernetes.pods.clear();
        // The old context's namespaces would offer names this one lacks.
        self.kubernetes.namespaces.clear();
        self.kubernetes.context = Some(context);
        self.read_namespaces(cx);
    }

    fn choose_namespace(&mut self, namespace: String, cx: &mut Context<Self>) {
        self.kubernetes.picking = None;
        self.kubernetes.pods.clear();
        self.kubernetes.namespace = Some(namespace);
        self.read_pods(cx);
    }

    /// The Refresh button: the contexts again when none were read, else the
    /// pods. A read under way is left to finish, as a new one would replace
    /// it, and it may be the namespaces of a context just chosen.
    pub(super) fn refresh_kubernetes(&mut self, cx: &mut Context<Self>) {
        if self.kubernetes.loading {
            return;
        }
        if self.kubernetes.contexts.is_empty() {
            self.read_contexts(cx);
        } else if !self.kubernetes.namespaces.is_empty() {
            self.read_pods(cx);
        } else {
            self.read_namespaces(cx);
        }
    }

    /// Asks the window for `pod`'s tab.
    fn open_pod(&mut self, action: Action, pod: &str, cx: &mut Context<Self>) {
        let (Some(context), Some(namespace)) = (
            self.kubernetes.context.clone(),
            self.kubernetes.namespace.clone(),
        ) else {
            return;
        };
        cx.emit(Event::OpenKube(Box::new(Launch {
            action,
            context,
            namespace,
            pod: pod.to_owned(),
        })));
    }

    pub(super) fn render_kubernetes(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = &self.look;
        let theme = &look.theme;
        let kube = &self.kubernetes;
        let picker = |pick: Pick, id: &'static str, label: &'static str, value: Option<&String>| {
            look.button(
                id,
                format!("{}: {}", tr(label), value.map_or("—", String::as_str)),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let open = this.kubernetes.picking == Some(pick);
                this.kubernetes.picking = (!open).then_some(pick);
                cx.notify();
            }))
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(picker(
                Pick::Context,
                "kube-context",
                "Context",
                kube.context.as_ref(),
            ))
            .child(picker(
                Pick::Namespace,
                "kube-namespace",
                "Namespace",
                kube.namespace.as_ref(),
            ))
            .child(
                look.icon_button("kube-refresh", "icons/refresh.svg")
                    .tooltip({
                        let (foreground, surface) = (theme.foreground, theme.surface);
                        move |_, cx| {
                            cx.new(|_| crate::usage::Hint {
                                text: tr("Refresh").into(),
                                foreground,
                                surface,
                            })
                            .into()
                        }
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_kubernetes(cx))),
            );
        let choices = kube.picking.map(|pick| {
            let (names, current) = match pick {
                Pick::Context => (&kube.contexts, kube.context.as_ref()),
                Pick::Namespace => (&kube.namespaces, kube.namespace.as_ref()),
            };
            div()
                .id("kube-choices")
                .debug_selector(|| "kube-choices".into())
                .flex()
                .flex_col()
                .max_h(px(220.))
                .overflow_y_scroll()
                .rounded(px(crate::config::corners::control()))
                .border_1()
                .border_color(rgb(theme.active))
                .children(names.iter().enumerate().map(|(index, name)| {
                    let chosen = Some(name) == current;
                    let name = name.clone();
                    div()
                        .id(("kube-choice", index))
                        .px_2()
                        .py_1()
                        .cursor_pointer()
                        .when(chosen, |row| row.bg(rgb(theme.active)))
                        .hover(|row| row.bg(rgb(theme.active)))
                        .child(name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| match pick {
                            Pick::Context => this.choose_context(name.clone(), cx),
                            Pick::Namespace => this.choose_namespace(name.clone(), cx),
                        }))
                }))
        });
        let status = match (&kube.error, kube.loading) {
            (Some(error), _) => div()
                .debug_selector(|| "kube-error".into())
                .text_color(rgb(look.hue(RED)))
                .child(error.clone()),
            (None, true) if kube.pods.is_empty() => look.muted(tr("Reading the cluster\u{2026}")),
            (None, _) if kube.started && kube.contexts.is_empty() && !kube.loading => {
                look.muted(tr("No kubeconfig context"))
            }
            (None, _) => look.muted(match kube.cut {
                true => trf("the first {} pods", &[&kube.pods.len()]),
                false => trf("{} pods", &[&kube.pods.len()]),
            }),
        };
        let now = chrono::Utc::now();
        let rows = kube.pods.iter().enumerate().map(|(index, pod)| {
            let hue = match pod.health() {
                Health::Good => GREEN,
                Health::Waiting => YELLOW,
                Health::Bad => RED,
            };
            let action = |action: Action, id: &'static str, label: &'static str| {
                let name = pod.name.clone();
                // An `Arc<str>`: cloning it per button allocates nothing.
                look.button((id, index), tr(label), false)
                    .debug_selector(move || format!("{id}-{index}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_pod(action, &name, cx)))
            };
            div()
                .id(("kube-pod", index))
                .flex()
                .items_center()
                .gap_3()
                .py_1()
                .border_b_1()
                .border_color(rgb(theme.active))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(SharedString::from(pod.name.clone())),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(150.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(look.dot(look.hue(hue), 7.))
                        .child(
                            div()
                                .truncate()
                                .child(SharedString::from(pod.status.clone())),
                        ),
                )
                .child(
                    look.mono(format!("{}/{}", pod.ready, pod.containers))
                        .flex_none()
                        .w(px(40.)),
                )
                .child(look.mono(pod.restarts.to_string()).flex_none().w(px(36.)))
                .child(look.muted(age(pod.started, now)).flex_none().w(px(36.)))
                .child(action(Action::Logs, "kube-logs", "Logs"))
                .child(action(Action::Shell, "kube-shell", "Shell"))
                .child(action(Action::Describe, "kube-describe", "Describe"))
        });
        div()
            .id("orchestrator-kubernetes")
            .debug_selector(|| "orchestrator-kubernetes".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(look.small())
            .child(header)
            .children(choices)
            .child(status)
            .children(rows)
            .into_any_element()
    }
}
