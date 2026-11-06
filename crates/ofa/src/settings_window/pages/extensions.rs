//! Settings › Plugins › Extensions: Herdr's plugins, Claude Code's plugins, MCP servers,
//! skills, and agents. Turning a plugin on or off and removing an MCP server
//! run at once; installing and uninstalling wait for a second click, since
//! they change what runs. Every read and change runs on a worker through
//! `crate::extensions`, so the page never blocks on a tool's command.

use super::super::{SettingsWindow, ui};
use crate::{
    extensions::{self, Entry, Op, Plugin, Server, ServerStatus, Snapshot},
    i18n::{tr, trk},
    search_input::SearchInput,
};
use gpui::{prelude::*, *};
use std::sync::Arc;

/// Which list the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) enum Tab {
    Herdr,
    Claude,
    Mcp,
    Skills,
    Agents,
}

impl Tab {
    const ALL: [(Tab, &'static str); 5] = [
        (Tab::Herdr, "Herdr plugins"),
        (Tab::Claude, "Claude plugins"),
        (Tab::Mcp, "MCP servers"),
        (Tab::Skills, "Skills"),
        (Tab::Agents, "Agents"),
    ];
}

/// The page's own state. The lists come from the last `extensions::load`.
pub(in crate::settings_window) struct ExtensionsPage {
    /// A change waiting for its second click.
    pending: Option<Op>,
    error: Option<String>,
    /// The install field, for the current plugin tab.
    /// The search field narrowing every list.
    filter: Option<Entity<SearchInput>>,
    /// Counts reloads, so only the latest one's lists are shown.
    generation: u64,
    install: Option<Entity<SearchInput>>,
    in_flight: usize,
    loading: bool,
    snapshot: Option<Arc<Snapshot>>,
    tab: Tab,
    theme: crate::config::Theme,
}

impl ExtensionsPage {
    pub(in crate::settings_window) fn new(theme: crate::config::Theme) -> Self {
        Self {
            pending: None,
            error: None,
            filter: None,
            generation: 0,
            install: None,
            in_flight: 0,
            loading: false,
            snapshot: None,
            tab: Tab::Herdr,
            theme,
        }
    }

    pub(in crate::settings_window) fn set_look(&mut self, theme: &crate::config::Theme) {
        if &self.theme != theme {
            self.theme = theme.clone();
        }
    }

    /// Reads every list again, off the UI thread.
    pub(in crate::settings_window) fn reload(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.generation += 1;
        let generation = self.generation;
        let task = cx
            .background_executor()
            .spawn(async move { extensions::load() });
        cx.spawn(async move |this, cx| {
            let snapshot = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.loading = false;
                this.snapshot = Some(Arc::new(snapshot));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Runs `op` off the UI thread, then reads the lists again.
    pub(in crate::settings_window) fn act(&mut self, op: Op, cx: &mut Context<Self>) {
        self.pending = None;
        self.in_flight += 1;
        let op_done = op.clone();
        let task = cx
            .background_executor()
            .spawn(async move { extensions::apply(&op) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.in_flight = this.in_flight.saturating_sub(1);
                if result.is_ok() {
                    this.show_applied(&op_done);
                }
                this.error = result.err().map(|error| error.to_string());
                // A reload started before the change would show the old lists.
                this.loading = false;
                this.reload(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows a switch that took effect at once, rather than after the reload,
    /// which waits on every tool's list and can take many seconds.
    fn show_applied(&mut self, op: &Op) {
        let (id, enabled, herdr) = match op {
            Op::HerdrEnable { id, enabled } => (id, *enabled, true),
            Op::ClaudeEnable { id, enabled } => (id, *enabled, false),
            _ => return,
        };
        let Some(snapshot) = self.snapshot.as_mut() else {
            return;
        };
        let snapshot = Arc::make_mut(snapshot);
        let plugins = if herdr {
            &mut snapshot.herdr_plugins
        } else {
            &mut snapshot.claude_plugins
        };
        if let Some(plugin) = plugins.iter_mut().find(|plugin| &plugin.id == id) {
            plugin.enabled = enabled;
        }
    }

    /// The search field, made once; it narrows every list of the page.
    fn filter_field(&mut self, cx: &mut Context<Self>) -> Entity<SearchInput> {
        if let Some(field) = &self.filter {
            return field.clone();
        }
        let field = cx.new(SearchInput::new);
        field.update(cx, |input, cx| {
            input.set_placeholder(tr("Search extensions…"), cx)
        });
        self.filter = Some(field.clone());
        field
    }

    /// The install field, made once when the page first shows an install row.
    fn install_field(&mut self, cx: &mut Context<Self>) -> Entity<SearchInput> {
        if let Some(field) = &self.install {
            return field.clone();
        }
        let field = cx.new(SearchInput::new);
        field.update(cx, |input, cx| {
            input.set_placeholder(tr("owner/repo for Herdr, name@marketplace for Claude"), cx)
        });
        self.install = Some(field.clone());
        field
    }

    /// Asks for `op`: a second click confirms it.
    fn ask(&mut self, op: Op, cx: &mut Context<Self>) {
        self.pending = if self.pending.as_ref() == Some(&op) {
            None
        } else {
            Some(op)
        };
        cx.notify();
    }
}

impl Render for ExtensionsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let entity = cx.entity();
        let tab = self.tab;
        let mut page = div()
            .flex()
            .flex_col()
            .min_w_0()
            .debug_selector(|| "extensions-page".into())
            .child(ui::section(&theme, trk("Extensions"), None))
            .child(
                div()
                    .debug_selector(|| "extensions-tabs".into())
                    .child(ui::segmented(
                        &theme,
                        "extensions-tabs-strip",
                        &Tab::ALL.map(|(tab, label)| (tab, trk(label))),
                        Some(tab),
                        true,
                        move |picked, _, cx| {
                            entity.update(cx, |page, cx| {
                                page.tab = picked;
                                page.pending = None;
                                cx.notify();
                            })
                        },
                    )),
            );
        page = page.child(self.toolbar(cx));
        if self.in_flight > 0 || (self.loading && self.snapshot.is_some()) {
            page = page.child(
                div()
                    .debug_selector(|| "extensions-busy".into())
                    .py(px(4.))
                    .text_color(rgb(theme.muted))
                    .child(tr("Working...")),
            );
        }
        if let Some(error) = self.error.clone() {
            page = page.child(
                div()
                    .debug_selector(|| "extensions-error".into())
                    .py(px(6.))
                    .text_color(rgb(theme.danger()))
                    .child(error),
            );
        }
        let Some(snapshot) = self.snapshot.clone() else {
            return page.child(
                div()
                    .py(px(8.))
                    .text_color(rgb(theme.muted))
                    .child(tr("Reading your extensions…")),
            );
        };
        if !snapshot.errors.is_empty() {
            page = page.child(
                div()
                    .py(px(6.))
                    .text_color(rgb(theme.muted))
                    .child(snapshot.errors.join(" · ")),
            );
        }
        let filter = self.filter_field(cx);
        let query = filter.read(cx).text().trim().to_lowercase();
        page = page.child(filter);
        match self.tab {
            Tab::Herdr => page.child(self.install_row(cx)).children(
                snapshot
                    .herdr_plugins
                    .iter()
                    .filter(|plugin| hit(&query, &[&plugin.name, &plugin.id, &plugin.description]))
                    .map(|plugin| self.plugin_row(plugin, true, cx)),
            ),
            Tab::Claude => page.child(self.install_row(cx)).children(
                snapshot
                    .claude_plugins
                    .iter()
                    .filter(|plugin| hit(&query, &[&plugin.name, &plugin.id, &plugin.description]))
                    .map(|plugin| self.plugin_row(plugin, false, cx)),
            ),
            Tab::Mcp => page.children(
                snapshot
                    .mcp
                    .iter()
                    .filter(|server| hit(&query, &[&server.name, &server.target]))
                    .map(|server| self.mcp_row(server, cx)),
            ),
            Tab::Skills => page.children(
                snapshot
                    .skills
                    .iter()
                    .filter(|entry| hit(&query, &[&entry.name, &entry.description]))
                    .map(|entry| self.entry_row("skill", entry)),
            ),
            Tab::Agents => page.children(
                snapshot
                    .agents
                    .iter()
                    .filter(|entry| hit(&query, &[&entry.name, &entry.description]))
                    .map(|entry| self.entry_row("agent", entry)),
            ),
        }
    }
}

/// Whether `query` (already lowercased) is empty or appears in one of `fields`.
pub(in crate::settings_window) fn hit(query: &str, fields: &[&String]) -> bool {
    query.is_empty()
        || fields
            .iter()
            .any(|field| field.to_lowercase().contains(query))
}

impl ExtensionsPage {
    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let refresh = ui::button(theme, "extensions-refresh", tr("Refresh"), !self.loading)
            .when(!self.loading, |button| {
                button.on_click(cx.listener(|this, _, _, cx| this.reload(cx)))
            });
        let mut bar = div().flex().justify_end().gap(px(6.)).py(px(6.));
        let all = match self.tab {
            Tab::Herdr => Some(Op::HerdrUpdateAll),
            Tab::Claude => Some(Op::ClaudeUpdateAll),
            _ => None,
        };
        if let Some(op) = all {
            let ask = op.clone();
            bar = bar.child(
                ui::button(
                    theme,
                    "extensions-update-all",
                    tr("Update all"),
                    !self.loading,
                )
                .when(!self.loading, |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| this.ask(ask.clone(), cx)))
                }),
            );
            if self.pending.as_ref() == Some(&op) {
                bar = bar.child(self.confirm_button(op, tr("Confirm update all"), cx));
            }
        }
        bar.child(refresh)
    }

    /// The install field and button, for the tabs that install plugins.
    fn install_row(&mut self, cx: &mut Context<Self>) -> Div {
        let field = self.install_field(cx);
        let theme = self.theme.clone();
        let spec = field.read(cx).text().trim().to_owned();
        let op = match self.tab {
            Tab::Herdr => Op::HerdrInstall { spec: spec.clone() },
            _ => Op::ClaudeInstall { id: spec.clone() },
        };
        let valid = !spec.is_empty();
        let mut button = ui::button(&theme, "extensions-install", tr("Install…"), valid);
        if valid {
            let ask = op.clone();
            button = button.on_click(cx.listener(move |this, _, _, cx| this.ask(ask.clone(), cx)));
        }
        let confirm = self.pending.as_ref() == Some(&op);
        let mut buttons = div().flex().justify_end().gap(px(6.)).child(button);
        if confirm {
            buttons = buttons.child(self.confirm_button(op, tr("Confirm install"), cx));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .py(px(6.))
            .child(field)
            .child(buttons)
    }

    fn plugin_row(&self, plugin: &Plugin, herdr: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let id = plugin.id.clone();
        let toggle_op = if herdr {
            Op::HerdrEnable {
                id: id.clone(),
                enabled: !plugin.enabled,
            }
        } else {
            Op::ClaudeEnable {
                id: id.clone(),
                enabled: !plugin.enabled,
            }
        };
        let uninstall_op = if herdr {
            Op::HerdrUninstall { id: id.clone() }
        } else {
            Op::ClaudeUninstall { id: id.clone() }
        };
        let update_op = if herdr {
            Op::HerdrUpdate { id: id.clone() }
        } else {
            Op::ClaudeUpdate { id: id.clone() }
        };
        let row_id = format!("extensions-plugin-{id}");
        let toggle = ui::toggle(theme, format!("{row_id}-toggle"), plugin.enabled, true)
            .on_click(cx.listener(move |this, _, _, cx| this.act(toggle_op.clone(), cx)));
        let title = if plugin.version.is_empty() {
            plugin.name.clone()
        } else {
            format!("{}  {}", plugin.name, plugin.version)
        };
        let detail = if plugin.description.is_empty() {
            id.clone()
        } else {
            format!("{} · {}", id, plugin.description)
        };
        let confirm = self.pending.as_ref() == Some(&uninstall_op);
        let confirm_update = self.pending.as_ref() == Some(&update_op);
        let mut controls = div().flex().gap(px(6.)).child(toggle);
        // A plugin synced from claude.ai is updated and removed there; Claude
        // Code refuses both here, so only its switch is offered.
        if !crate::dependencies::updatable(&id) {
            return ui::row(theme, row_id, title)
                .description(detail)
                .control(controls)
                .into_any_element();
        }
        controls = controls.child(
            ui::button(theme, format!("{row_id}-update"), tr("Update"), true).on_click(
                cx.listener({
                    let op = update_op.clone();
                    move |this, _, _, cx| this.ask(op.clone(), cx)
                }),
            ),
        );
        if confirm_update {
            controls = controls.child(self.confirm_button(update_op, tr("Confirm update"), cx));
        }
        controls = controls.child(
            ui::danger_button(theme, format!("{row_id}-uninstall"), tr("Uninstall"), true)
                .on_click(cx.listener({
                    let op = uninstall_op.clone();
                    move |this, _, _, cx| this.ask(op.clone(), cx)
                })),
        );
        if confirm {
            controls =
                controls.child(self.confirm_button(uninstall_op, tr("Confirm uninstall"), cx));
        }
        ui::row(theme, row_id, title)
            .description(detail)
            .control(controls)
            .into_any_element()
    }

    fn mcp_row(&self, server: &Server, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let status = match server.status {
            ServerStatus::Connected => tr("Connected"),
            ServerStatus::NeedsAuth => tr("Needs sign-in"),
            ServerStatus::Failed => tr("Failed"),
            ServerStatus::Unknown => tr("Unknown"),
        };
        let remove = Op::McpRemove {
            name: server.name.clone(),
        };
        let row_id = format!("extensions-mcp-{}", server.name);
        let confirm = self.pending.as_ref() == Some(&remove);
        let mut controls = div().flex().gap(px(6.)).child(
            ui::danger_button(theme, format!("{row_id}-remove"), tr("Remove"), true).on_click(
                cx.listener({
                    let op = remove.clone();
                    move |this, _, _, cx| this.ask(op.clone(), cx)
                }),
            ),
        );
        if confirm {
            controls = controls.child(self.confirm_button(remove, tr("Confirm remove"), cx));
        }
        ui::row(theme, row_id, server.name.clone())
            .description(format!("{status} · {}", server.target))
            .control(controls)
            .into_any_element()
    }

    fn entry_row(&self, kind: &'static str, entry: &Entry) -> AnyElement {
        let theme = &self.theme;
        let row_id = format!("extensions-{kind}-{}", entry.name);
        ui::row(theme, row_id, entry.name.clone())
            .description(if entry.description.is_empty() {
                kind.to_owned()
            } else {
                entry.description.clone()
            })
            .into_any_element()
    }

    /// The button that runs `op` once the user has asked for it.
    fn confirm_button(&self, op: Op, label: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        ui::button(&self.theme, "extensions-confirm", label, true).on_click(cx.listener(
            move |this, _, _, cx| {
                this.act(op.clone(), cx);
            },
        ))
    }
}

impl SettingsWindow {
    pub(in crate::settings_window) fn render_extensions(&mut self, cx: &mut Context<Self>) -> Div {
        let theme = self.theme.clone();
        let page = self
            .extensions
            .get_or_insert_with(|| cx.new(|_| ExtensionsPage::new(theme.clone())))
            .clone();
        page.update(cx, |page, cx| {
            page.set_look(&theme);
            if page.snapshot.is_none() && !page.loading {
                page.reload(cx);
            }
        });
        div().flex().flex_col().min_w_0().child(page)
    }
}
