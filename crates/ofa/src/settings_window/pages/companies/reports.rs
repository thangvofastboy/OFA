//! The Overview's reports: where the work is on its way from dispatch to
//! merge, and how the members compare on what they spent today and what
//! they got merged this week. Each is a bar list in one hue with its value
//! written beside the bar, so the bars compare at a glance and the numbers
//! still read exactly. They are drawn from what the Overview last read.
use super::{CompaniesPage, workflow::stage_label};
use crate::{
    company::{self, Company, Stage},
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};

/// Members a report lists before "and N more"; the flow lists every stage.
const LISTED: usize = 6;

/// One bar of a report.
struct Bar {
    label: String,
    value: String,
    /// Its length against the longest bar, from 0 to 1.
    share: f32,
}

/// The bars for `values`, each as long as its share of the largest.
fn bars<'a>(
    values: impl IntoIterator<Item = (String, f64)>,
    format: impl Fn(f64) -> String + 'a,
) -> Vec<Bar> {
    let values: Vec<(String, f64)> = values.into_iter().collect();
    let most = values.iter().map(|(_, value)| *value).fold(0., f64::max);
    values
        .into_iter()
        .map(|(label, value)| Bar {
            share: if most > 0. {
                (value / most).clamp(0., 1.) as f32
            } else {
                0.
            },
            value: format(value),
            label,
        })
        .collect()
}

impl CompaniesPage {
    /// The reports, or nothing before the first read lands.
    pub(super) fn reports(&self, company: &Company, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(read) = self.last_read() else {
            return Vec::new();
        };
        let name = |id: &str| {
            company
                .member(id)
                .map_or_else(|| id.to_owned(), |member| member.name.clone())
        };
        let cards = company::board(
            company,
            &read.runs,
            &read.done,
            &company::live_workspaces(cx),
        );
        let flow = bars(
            Stage::ALL.iter().map(|stage| {
                let count = cards.iter().filter(|card| card.stage == *stage).count();
                (tr(stage_label(*stage)).to_owned(), count as f64)
            }),
            |count| format!("{count:.0}"),
        );
        let spend = bars(
            read.digest.members.iter().map(|(id, usd)| (name(id), *usd)),
            |usd| format!("${usd:.2}"),
        );
        let mut merged: Vec<(String, f64)> = read
            .merged
            .iter()
            .map(|(id, count)| (name(id), *count as f64))
            .collect();
        merged.sort_by(|a, b| b.1.total_cmp(&a.1));
        let merged = bars(merged, |count| format!("{count:.0}"));
        vec![
            self.report(
                "companies-report-flow",
                Stage::ALL.len(),
                [tr("Flow"), tr("No runs yet")],
                trf("{} runs from dispatch to merge", &[&cards.len()]),
                flow,
            ),
            self.report(
                "companies-report-spend",
                LISTED,
                [tr("Spend today by member"), tr("Nothing spent yet today")],
                trf("${} in all", &[&format!("{:.2}", read.digest.spend_usd)]),
                spend,
            ),
            self.report(
                "companies-report-merged",
                LISTED,
                [
                    tr("Merged this week by member"),
                    tr("Nothing merged yet this week"),
                ],
                trf(
                    "{} in all",
                    &[&read.merged.iter().map(|(_, count)| count).sum::<usize>()],
                ),
                merged,
            ),
        ]
    }

    /// One report: a card of up to `listed` bars, or `empty` when it has
    /// none to draw.
    fn report(
        &self,
        id: &'static str,
        listed: usize,
        text: [&str; 2],
        summary: String,
        bars: Vec<Bar>,
    ) -> Div {
        let [title, empty] = text;
        let theme = &self.theme;
        let tone = theme.ink(theme.primary());
        let more = bars.len().saturating_sub(listed);
        let drawn = bars.iter().any(|bar| bar.share > 0.);
        let rows = bars.into_iter().take(listed).enumerate().map(|(row, bar)| {
            div()
                .debug_selector(move || format!("{id}-{row}"))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(rems(12. / 16.))
                .child(
                    div()
                        .w(px(110.))
                        .flex_none()
                        .truncate()
                        .text_color(rgb(theme.subtext()))
                        .child(bar.label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(8.))
                        .rounded_full()
                        .bg(rgb(theme.active))
                        .child(
                            div()
                                .h_full()
                                .w(relative(bar.share))
                                .rounded_full()
                                .bg(rgb(tone)),
                        ),
                )
                .child(
                    div()
                        .w(px(56.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .child(bar.value),
                )
        });
        let card = self.card(id, title.to_owned()).child(self.small(summary));
        if !drawn {
            return card.child(self.small(empty.to_owned()));
        }
        card.children(rows).when(more > 0, |card| {
            card.child(self.small(trf("and {} more", &[&more])))
        })
    }
}

#[cfg(test)]
mod tests;
