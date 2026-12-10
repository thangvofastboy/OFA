//! The user's groups in the spaces and agents lists: each group's header,
//! which folds its members, and the arrangement the lists paint, shortcuts
//! step through, and numbered rows count. The arrangement itself is pure and
//! lives in `sidebar_groups`.

use super::{metrics, visible_workspace_entries};
use crate::HerdrWindow;
use crate::config::corners;
use crate::sidebar_groups::{Arrangement, Kind, Member, Slot, flatten};
use gpui::{prelude::*, *};
use herdr_client::protocol::{ClientShellAgent, ClientShellSnapshot};
use std::collections::HashSet;

/// A workspace row as `visible_workspace_entries` lists it: its index in the
/// snapshot, whether it is a folded checkout under its repository, and that
/// repository's key when it heads a group.
pub(crate) type SpaceEntry = (usize, bool, Option<String>);

/// Splits a host's rows into units: a checkout row with the linked checkouts
/// folded under it, which a group moves as one.
fn units(entries: Vec<SpaceEntry>) -> Vec<Vec<SpaceEntry>> {
    let mut units: Vec<Vec<SpaceEntry>> = Vec::new();
    for entry in entries {
        match units.last_mut() {
            Some(unit) if entry.1 => unit.push(entry),
            _ => units.push(vec![entry]),
        }
    }
    units
}

impl HerdrWindow {
    /// The rows of one host's spaces, in the order they are painted under
    /// `arrangement`. Headers appear only under [`Arrangement::Grouped`].
    pub(super) fn space_slots(
        &self,
        endpoint_index: usize,
        snapshot: &ClientShellSnapshot,
        collapsed: &HashSet<String>,
        arrangement: Arrangement,
    ) -> Vec<Slot<SpaceEntry>> {
        let Some(endpoint) = self.endpoints.get(endpoint_index) else {
            return Vec::new();
        };
        let units: Vec<(Option<Member>, Vec<SpaceEntry>)> =
            units(visible_workspace_entries(&snapshot.workspaces, collapsed))
                .into_iter()
                .map(|unit| {
                    let member = unit.first().and_then(|(index, _, _)| {
                        Some(Member {
                            endpoint: endpoint.id.clone(),
                            id: snapshot.workspaces.get(*index)?.workspace_id.clone(),
                        })
                    });
                    (member, unit)
                })
                .collect();
        let slots = crate::sidebar_groups::arrange(
            units,
            |(member, _)| member.clone(),
            &self.sidebar_groups.spaces,
            arrangement,
        );
        flatten(crate::sidebar_groups::map_items(slots, |(_, unit)| unit))
    }

    /// The agents the panel paints, in order, with the group headers among
    /// them under [`Arrangement::Grouped`]. Favorites come first, out of
    /// their groups, each part in the order it had (`sidebar::favorites`).
    pub(super) fn agent_slots(
        &self,
        arrangement: Arrangement,
    ) -> Vec<Slot<(usize, &ClientShellAgent)>> {
        let (favorites, rest): (Vec<_>, Vec<_>) = if self.agent_favorites.any() {
            let hosts = self.favorite_hosts();
            self.listed_agents()
                .into_iter()
                .partition(|(index, agent)| self.favorite_in(&hosts, *index, &agent.pane_id))
        } else {
            (Vec::new(), self.listed_agents())
        };
        let units: Vec<(Option<Member>, (usize, &ClientShellAgent))> = rest
            .into_iter()
            .map(|(index, agent)| {
                let member = self.endpoints.get(index).map(|endpoint| Member {
                    endpoint: endpoint.id.clone(),
                    id: agent.pane_id.clone(),
                });
                (member, (index, agent))
            })
            .collect();
        let slots = crate::sidebar_groups::arrange(
            units,
            |(member, _)| member.clone(),
            &self.sidebar_groups.agents,
            arrangement,
        );
        favorites
            .into_iter()
            .map(Slot::Item)
            .chain(crate::sidebar_groups::map_items(slots, |(_, agent)| agent))
            .collect()
    }

    /// A group's header: its colour and name, its member count, and a chevron
    /// that folds the group when clicked.
    pub(super) fn group_header(
        &self,
        kind: Kind,
        index: usize,
        count: usize,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &self.theme;
        let name = self
            .sidebar_groups
            .of(kind)
            .get(index)
            .map_or_else(String::new, |group| group.name.clone());
        let tint = crate::icons::name_tint(&name, theme.foreground);
        let chevron = if collapsed {
            "icons/chevron-right.svg"
        } else {
            "icons/chevron-down.svg"
        };
        let size = metrics::label_size(&self.config.sidebar);
        let key = match kind {
            Kind::Spaces => "spaces",
            Kind::Agents => "agents",
        };
        div()
            .id(SharedString::from(format!("sidebar-group-{key}-{index}")))
            .debug_selector(move || format!("sidebar-group-{key}-{index}"))
            .flex()
            .items_center()
            .gap(px(6.))
            .mt(px(4.))
            .px(px(8.))
            .py(px(3.))
            .rounded(px(corners::control()))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(theme.active)))
            .child(
                svg()
                    .path(chevron)
                    .size(px(12.))
                    .flex_none()
                    .text_color(rgb(tint)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(size))
                    .text_color(rgb(tint))
                    .child(name),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(size))
                    .text_color(rgb(theme.muted))
                    .child(format!("{count}")),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_sidebar_group(kind, index);
                cx.notify();
            }))
    }

    /// Folds or unfolds a group and keeps the choice.
    pub(crate) fn toggle_sidebar_group(&mut self, kind: Kind, index: usize) {
        self.sidebar_groups.toggle(kind, index);
        self.save_chrome();
    }
}

#[cfg(test)]
mod tests {
    // Not `use super::*`: gpui's glob brings its `test` macro into scope.
    use super::units;

    #[test]
    fn a_checkout_and_its_linked_checkouts_form_one_unit() {
        let entries = vec![
            (0, false, Some("repo".to_owned())),
            (1, true, None),
            (2, true, None),
            (3, false, None),
        ];
        let shapes: Vec<Vec<usize>> = units(entries)
            .iter()
            .map(|unit| unit.iter().map(|(index, _, _)| *index).collect())
            .collect();
        assert_eq!(shapes, vec![vec![0, 1, 2], vec![3]]);
    }
}
