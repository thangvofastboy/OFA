//! The hover card for a host's load: each share with a bar in its severity
//! colour, and the figures behind it.

use super::{
    CPU_WARN, DISK_WARN, MEMORY_WARN, Reading,
    render::{calm, gigabytes, severity, storage, uptime},
    sample::{Memory, Sample},
};
use crate::i18n::{tr, trf};
use crate::{config::Theme, usage::Host};
use gpui::{prelude::*, *};

const BAR_WIDTH: f32 = 120.;
const LABEL_WIDTH: f32 = 36.;
const SHARE_WIDTH: f32 = 40.;

/// Owns what it draws: a tooltip outlives the borrow of the reading, and a
/// tooltip builder runs once per hover.
#[derive(Clone)]
pub(crate) struct LoadDetails {
    host: SharedString,
    sample: Option<Sample>,
    error: Option<SharedString>,
    theme: Theme,
}

impl LoadDetails {
    pub(crate) fn new(reading: &Reading, host: &Host, theme: &Theme) -> Self {
        let host = match host {
            Host::Local => tr("This machine").to_owned(),
            Host::Ssh(target) => target.clone(),
            Host::Wsl(distro) => format!("WSL · {distro}"),
        };
        Self {
            host: host.into(),
            sample: reading.latest().copied(),
            error: reading.error().map(|error| error.to_owned().into()),
            theme: theme.clone(),
        }
    }
}

impl Render for LoadDetails {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(crate::config::corners::control()))
            .shadow_md()
            .text_size(px(12.))
            .text_color(rgb(theme.foreground))
            .bg(rgb(theme.surface))
            .child(div().text_color(rgb(theme.muted)).child(self.host.clone()));
        if let Some(sample) = self.sample {
            card = card.child(match sample.cpu {
                Some(cpu) => share_row("CPU", cpu, CPU_WARN, cpu_figures(&sample), theme),
                None => text_row("CPU", tr("CPU measuring…"), theme),
            });
            if let Some(memory) = sample.memory {
                card = card.child(share_row(
                    "MEM",
                    memory.percent(),
                    MEMORY_WARN,
                    memory_figures(memory),
                    theme,
                ));
            }
            if let Some(disk) = sample.disk {
                card = card.child(share_row(
                    "DISK",
                    disk.used_percent(),
                    DISK_WARN,
                    format!("{} / {}", storage(disk.available), storage(disk.total)),
                    theme,
                ));
            }
            if let Some(seconds) = sample.uptime {
                card = card.child(text_row("UP", uptime(seconds), theme));
            }
        }
        card.children(self.error.clone().map(|error| {
            div()
                .text_color(rgb(theme.ink(theme.palette[1])))
                .child(error)
        }))
    }
}

/// `CPU  12%  ▬▬▬▬  4 cores · load 0.52 0.61 0.70`.
fn share_row(label: &'static str, value: f32, warn: f32, figures: String, theme: &Theme) -> Div {
    let color = severity(value, warn, theme, calm(theme));
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(label_cell(label, theme))
        .child(
            div()
                .w(px(SHARE_WIDTH))
                .flex_none()
                .text_color(rgb(color))
                .child(format!("{value:.0}%")),
        )
        .child(
            div()
                .w(px(BAR_WIDTH))
                .h(px(6.))
                .flex_none()
                .rounded_full()
                .overflow_hidden()
                .bg(rgb(theme.active))
                .child(
                    div()
                        .h_full()
                        .w(px(BAR_WIDTH * value.clamp(0., 100.) / 100.))
                        .rounded_full()
                        .bg(rgb(color)),
                ),
        )
        .child(div().text_color(rgb(theme.muted)).child(figures))
}

fn text_row(label: &'static str, text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(label_cell(label, theme))
        .child(div().child(text.into()))
}

fn label_cell(label: &'static str, theme: &Theme) -> Div {
    div()
        .w(px(LABEL_WIDTH))
        .flex_none()
        .text_color(rgb(theme.muted))
        .child(label)
}

fn cpu_figures(sample: &Sample) -> String {
    let mut figures = Vec::new();
    if let Some(cores) = sample.cores {
        figures.push(trf("{} cores", &[&cores]));
    }
    if let Some([one, five, fifteen]) = sample.load {
        figures.push(trf(
            "load {}",
            &[&format!("{one:.2} {five:.2} {fifteen:.2}")],
        ));
    }
    figures.join(" · ")
}

fn memory_figures(memory: Memory) -> String {
    format!("{} / {}", gigabytes(memory.used), gigabytes(memory.total))
}
