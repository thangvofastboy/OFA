//! The agents list: every listed host's agents in the panel's one order, so a
//! blocked agent on one host can sit above an idle one on another.

use crate::i18n::tr;
use crate::sidebar_groups::{Arrangement, Kind, Slot};
use crate::{
    HerdrWindow, NavigationTarget,
    sidebar::{
        Indicators,
        agent_extra::agent_extra,
        agent_name,
        agents::{agent_place, state_label, status_text},
        cell::{AgentRow, Cell, RowContext, RowData, layout_for},
        favorites::Marks,
        layout::SidebarLook,
        line_height, tokens, wash,
    },
};
use gpui::{prelude::*, *};
use herdr_client::protocol::{ClientShellAgent, ClientShellSnapshot};

impl HerdrWindow {
    /// Appends a row for each agent `panel_agents` lists, in that order, and
    /// returns the list with how many rows it painted and where the selected
    /// host's focused agent sits among them, for the reveal. A row's host
    /// shapes its own context, as the agent may belong to any listed host.
    pub(super) fn append_agent_rows(
        &self,
        mut list: Stateful<Div>,
        indicators: Indicators,
        look: SidebarLook,
        width: f32,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, usize, Option<usize>) {
        let font = &self.config.sidebar;
        let theme = &self.theme;
        let multi = self.endpoints.len() > 1;
        // `count` is the agent rows painted, for the gaps. `children` is every
        // row painted, headers included, which is what the reveal scrolls to.
        let mut count = 0;
        let mut children = 0;
        let mut focused = None;
        // Favorites come first (`agent_slots`): a heading over them and a
        // rule under them, which count as children for the reveal.
        let mut marks = Marks::default();
        let hosts = self.favorite_hosts();
        for slot in self.agent_slots(Arrangement::Grouped) {
            let (index, agent) = match slot {
                Slot::Item(item) => item,
                Slot::Header {
                    group,
                    count,
                    collapsed,
                } => {
                    if let Some(mark) = marks.next(false) {
                        list = list.child(self.favorites_mark(mark, look));
                        children += 1;
                    }
                    list = list.child(self.group_header(Kind::Agents, group, count, collapsed, cx));
                    children += 1;
                    continue;
                }
            };
            let Some(endpoint) = self.endpoints.get(index) else {
                continue;
            };
            let selected = index == self.selected_endpoint;
            let live = if selected { &self.live } else { &endpoint.live };
            let Some(snapshot) = live.snapshot.as_deref() else {
                continue;
            };
            let row_cx = RowContext {
                indicators,
                font,
                theme,
                look,
                width,
                // Agents list under their own heading, not under a host, but
                // each carries its host's colour.
                nest: 0.,
                mark: wash::HostMark::resolve(
                    &self.config.sidebar_style,
                    &endpoint.label,
                    selected,
                    theme,
                ),
                host: (multi && endpoint.id != crate::endpoint::LOCAL)
                    .then_some(endpoint.label.as_str()),
            };
            let Some(lines) = self.configured_agent_lines(agent, snapshot, row_cx.host) else {
                continue;
            };
            let favorite = self.favorite_in(&hosts, index, &agent.pane_id);
            if let Some(mark) = marks.next(favorite) {
                list = list.child(self.favorites_mark(mark, look));
                children += 1;
            }
            if selected && agent.focused {
                focused = Some(children);
            }
            let gap = self.agent_row_gap(count);
            count += 1;
            children += 1;
            let cell = self.agent_cell(index, agent, snapshot, &row_cx, lines, gap, favorite, cx);
            list = list.child(self.with_sub_agents(cell, index, agent, &row_cx, cx));
        }
        (list, count, focused)
    }

    /// What the agents' rows read from a snapshot beyond its structure: the
    /// configured token keys and which terminal title shows. Herdr's own row
    /// shows neither, unless the session title setting adds the stripped one.
    pub(crate) fn sidebar_reads(&self) -> crate::state::quiet::SidebarReads {
        use crate::config::AgentToken;
        use crate::state::quiet::Titles;
        let mut tokens = std::collections::BTreeSet::new();
        let mut titles = if self.config.show_agent_session_titles {
            Titles::ClaudeStripped
        } else {
            Titles::None
        };
        if self.custom_agent_rows() {
            let layout = &self.config.sidebar_layout.agents;
            for token in layout
                .rows_by_agent
                .values()
                .chain(std::iter::once(&layout.rows))
                .flatten()
                .flatten()
            {
                match &token.token {
                    AgentToken::Custom(name) => {
                        tokens.insert(name.clone());
                    }
                    AgentToken::TerminalTitle => titles = Titles::Raw,
                    AgentToken::TerminalTitleStripped => titles = titles.max(Titles::Stripped),
                    _ => {}
                }
            }
        }
        crate::state::quiet::SidebarReads::Agents { tokens, titles }
    }

    /// Whether the agents' rows follow a configured `[sidebar_layout.agents]`.
    fn custom_agent_rows(&self) -> bool {
        self.config.usage.inline
            && self.config.sidebar_layout.agents != crate::config::AgentLayout::default()
    }

    /// The lines a configured agent row shows, empty for Herdr's own row, or
    /// None when the configured rows leave this agent out.
    pub(super) fn configured_agent_lines(
        &self,
        agent: &ClientShellAgent,
        snapshot: &ClientShellSnapshot,
        host: Option<&str>,
    ) -> Option<Vec<Vec<tokens::ResolvedToken>>> {
        if !self.custom_agent_rows() {
            return Some(Vec::new());
        }
        tokens::agent_rows(&self.config.sidebar_layout.agents, agent, snapshot, host)
    }

    /// Space above the agent row painted `count`-th in its list: a
    /// configured `row_gap` between configured rows, none otherwise.
    pub(super) fn agent_row_gap(&self, count: usize) -> f32 {
        if self.custom_agent_rows() && count > 0 {
            f32::from(self.config.sidebar_layout.agents.row_gap) * line_height(&self.config.sidebar)
        } else {
            0.
        }
    }

    /// One agent's row, for the agents list or under its device's header:
    /// the agent of endpoint `index`, drawn in `row_cx`, that shows its pane
    /// when clicked.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn agent_cell(
        &self,
        index: usize,
        agent: &ClientShellAgent,
        snapshot: &ClientShellSnapshot,
        row_cx: &RowContext,
        lines: Vec<Vec<tokens::ResolvedToken>>,
        gap: f32,
        favorite: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let rows = layout_for(self.config.layout.mode);
        let multi = self.endpoints.len() > 1;
        let selected = index == self.selected_endpoint;
        let endpoint_id = self
            .endpoints
            .get(index)
            .map(|endpoint| endpoint.id.clone())
            .unwrap_or_default();
        let id = agent.pane_id.clone();
        let navigate_endpoint = endpoint_id.clone();
        let menu_endpoint = endpoint_id.clone();
        let menu_pane = id.clone();
        let menu_open = selected && self.pane_menu_target() == Some(id.as_str());
        let drafted = self.draft_row_cx(&endpoint_id, &id, row_cx);
        let pencil = drafted
            .is_some()
            .then(|| self.draft_pencil(&endpoint_id, &id));
        let star = favorite.then(|| self.agent_star(index, &id, cx)).flatten();
        // The pencil and the star share one slot at the row's end.
        let narrowed = drafted.or_else(|| star.is_some().then(|| self.star_row_cx(row_cx)));
        Cell::new(
            rows,
            RowData::Agent(AgentRow {
                key: format!("agent-{id}"),
                name: agent_name(agent),
                icon: crate::icons::AgentIcon::from_identity(agent.agent.as_deref()),
                status: agent.agent_status,
                place: agent_place(agent, snapshot),
                status_text: self
                    .config
                    .sidebar_layout
                    .agents
                    .shows_status_text(agent.agent.as_deref())
                    .then(|| state_label(agent, tr(status_text(agent.agent_status)))),
                lines,
                extra: agent_extra(
                    agent,
                    snapshot,
                    self.config.show_agent_session_titles,
                    self.config.show_agent_branches,
                ),
            }),
            narrowed.as_ref().unwrap_or(row_cx),
        )
        .selected(selected && agent.focused)
        .highlighted(menu_open)
        .row()
        .when_some(pencil, |row, pencil| row.relative().child(pencil))
        .when_some(star, |row, star| row.relative().child(star))
        .when(gap > 0., |row| row.mt(px(gap)))
        .id(SharedString::from(format!("agent-{endpoint_id}-{id}")))
        .when(multi, |row| {
            row.debug_selector(|| format!("agent-{endpoint_id}-{id}"))
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_agent_menu(&menu_endpoint, &menu_pane, event.position, window, cx);
            }),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.navigate_endpoint(&navigate_endpoint, NavigationTarget::Pane(&id), cx);
            window.focus(&this.focus, cx);
        }))
    }
}
