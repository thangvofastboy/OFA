//! The status bar along the window's foot. `[status_bar]` chooses which of
//! its items show and how compactly, so a crowded bar can give room back.

use super::HerdrWindow;
use crate::i18n::{tr, trf};
use crate::{
    APP_VERSION,
    config::status_bar::{Button, Slot, StatusBar},
    state::ConnectionStatus,
};
use gpui::{prelude::*, *};
use std::time::Duration;

/// The status bar's 24-unit SVG icons pad their artwork, so they are drawn at
/// this size to look as large as the 12px ring of the report-issue button.
const STATUS_GLYPH: f32 = 16.;

/// The widest the focused agent's model gets, so a long name cannot crowd out
/// the usage after it.
const MODEL_WIDTH: f32 = 160.;
/// The widest the Claude profile's name gets, for the same reason.
pub(super) const PROFILE_WIDTH: f32 = 120.;

impl HerdrWindow {
    /// The bar's height, which grows with the UI font.
    pub(super) fn status_bar_height(&self) -> f32 {
        (self.config.ui.size * 1.5 + 4.).max(22.)
    }

    pub(super) fn render_status_bar(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let status = (!matches!(self.live.status, ConnectionStatus::Connected)
            || self.local_error.is_some()
            || self.live.error.is_some())
        .then(|| self.live.status_text(self.local_error.as_deref()));
        let items = self.config.status_bar;
        let height = px(self.status_bar_height());
        let usage = self.render_usage(cx);
        let has_usage = usage.is_some();
        div()
            .id("connection-status")
            .debug_selector(|| "connection-status".into())
            // Windows pages draw above the bar's tooltips, so those under
            // where a tooltip shows hide while the pointer is over the bar.
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hover_status_bar(*hovered, cx);
            }))
            .relative()
            .children(self.status_bar_probe())
            .flex()
            .flex_none()
            .h(height)
            .overflow_hidden()
            .items_center()
            .gap(px(6.))
            .px_3()
            .bg(self.fill().panel(self.theme.surface))
            .children(self.hairline(super::app_chrome::Edge::Top))
            .text_color(rgb(self.theme.foreground))
            // First, at the bar's left end: the process monitor, which
            // opens as a drawer down the window's left side.
            .when(items.processes.shown(), |bar| {
                bar.child(
                    self.status_button(
                        "status-processes",
                        glyph("icons/pulse.svg", self.icon_tint(2, self.theme.foreground)),
                        tr("App Processes"),
                        items.processes,
                    )
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open_app_processes(window, cx)),
                    ),
                )
            })
            .children(self.render_agent_model(cx))
            .children(usage)
            .when_some(
                self.prefix_armed
                    .then(|| self.keymap().prefix_label())
                    .flatten(),
                |bar, prefix| {
                    bar.child(
                        div()
                            .debug_selector(|| "prefix-armed".into())
                            .flex_none()
                            .px(px(6.))
                            .rounded(px(crate::config::corners::small()))
                            .bg(rgb(self.theme.active))
                            .child(prefix),
                    )
                },
            )
            // The mode has no control on screen, so it says how it works.
            .when(self.resize_mode, |bar| {
                bar.child(
                    div()
                        .debug_selector(|| "resize-mode".into())
                        .flex_none()
                        .px(px(6.))
                        .rounded(px(crate::config::corners::small()))
                        .bg(rgb(self.theme.active))
                        .child(tr("Resize")),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(self.theme.muted))
                        .child(tr("h j k l or arrows resize, Esc ends")),
                )
            })
            .when(!self.live.status.is_connected(), |bar| {
                bar.child(self.connection_dot())
            })
            .child(
                div()
                    .when(!has_usage || status.is_some(), |row| row.flex_1())
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when_some(status, |row, status| {
                        row.child(
                            div()
                                .debug_selector(|| "connection-message".into())
                                .child(status),
                        )
                    }),
            )
            .children(self.render_update_chips(cx))
            .children(self.render_autopilot_chip(cx))
            .children(self.render_listening_ports(cx))
            .children(self.render_system_load())
            .children(self.render_claude_status(cx))
            .children(
                items
                    .order
                    .0
                    .iter()
                    .filter_map(|slot| self.status_slot(*slot, items, cx)),
            )
            .child(
                self.status_pill(div())
                    .id("status-version")
                    .debug_selector(|| "status-version".into())
                    .flex()
                    .items_center()
                    .when(self.config.interface.is_app(), |version| version.px_2())
                    .flex_none()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(self.theme.active)))
                    // A waiting update is the one status here worth
                    // interrupting for, so it takes the accent color
                    // the rest of the chrome reserves for chosen rows.
                    .text_color(rgb(if self.updater.update_available() {
                        self.theme.primary()
                    } else {
                        self.theme.muted
                    }))
                    .child(if self.updater.update_available() {
                        tr("Update available")
                    } else {
                        APP_VERSION
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_app_update(false, window, cx);
                    })),
            )
    }

    /// The focused agent's model, from the `model` and `effort` tokens its
    /// integration reports. For Claude, clicking it opens Claude's own model
    /// picker; other agents show the model only.
    fn render_agent_model(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let agent = self.focused_agent()?;
        let label = model_label(agent)?;
        let segment = self
            .status_pill(div().flex().items_center())
            .id("agent-model")
            .debug_selector(|| "agent-model".into())
            .flex_none()
            .max_w(px(MODEL_WIDTH))
            .px(px(6.))
            .rounded(px(crate::config::corners::control()))
            .text_color(rgb(self.theme.muted))
            .child(div().min_w_0().truncate().child(label));
        if !has_model_picker(agent) {
            return Some(segment);
        }
        Some(
            segment
                .cursor_pointer()
                .hover(|s| s.bg(rgb(self.theme.active)))
                .tooltip(self.hint(tr("Change model")))
                .on_click(cx.listener(|this, _, _, cx| this.open_agent_model_picker(cx))),
        )
    }

    fn focused_agent(&self) -> Option<&herdr_client::protocol::ClientShellAgent> {
        let snapshot = self.live.snapshot.as_ref()?;
        snapshot.agents.iter().find(|agent| agent.focused)
    }

    /// Types `/model` into the focused agent and focuses its pane, so the
    /// agent's own picker, with its full list and effort control, takes over.
    fn open_agent_model_picker(&mut self, cx: &mut Context<Self>) {
        self.run_agent_command("/model", cx);
    }

    /// Types a slash command into the focused Claude agent and focuses its
    /// pane. The text goes after an unsent prompt, if there is one.
    fn run_agent_command(&mut self, command: &'static str, cx: &mut Context<Self>) {
        self.send_to_claude_agent(command_input(command), cx);
    }

    /// Types a saved text into the focused agent, without Enter, so the user
    /// can change it and send it.
    pub(crate) fn type_into_focused_agent(&mut self, text: &str, cx: &mut Context<Self>) {
        let events = [herdr_client::protocol::ClientPaneInputEvent::TextCommit(
            text.into(),
        )];
        self.send_to_agent(events, cx);
    }

    /// Sends a short command line (e.g. `/compact`, `/status`) + Enter to the focused agent.
    pub(crate) fn send_quick_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.send_to_agent(command_input(text), cx);
    }

    fn send_to_claude_agent(
        &mut self,
        events: [herdr_client::protocol::ClientPaneInputEvent; 2],
        cx: &mut Context<Self>,
    ) {
        if !self.focused_agent().is_some_and(has_model_picker) {
            return;
        }
        self.send_to_agent(events, cx);
    }

    fn send_to_agent<const N: usize>(
        &mut self,
        events: [herdr_client::protocol::ClientPaneInputEvent; N],
        cx: &mut Context<Self>,
    ) {
        let Some(pane) = self.focused_agent().map(|agent| agent.pane_id.clone()) else {
            return;
        };
        let Some(boot) = self.live.snapshot.as_ref().map(|s| s.boot_id.clone()) else {
            return;
        };
        let endpoint = self.endpoints[self.selected_endpoint].id.clone();
        let typed = self.endpoints[self.selected_endpoint]
            .connection
            .handle
            .as_ref()
            .ok_or(crate::Error::NotConnected)
            .and_then(|handle| Ok(handle.send_input(&boot, &pane, events)?));
        if let Err(error) = typed {
            tracing::warn!(%error, "Could not type into the agent");
            return;
        }
        self.navigate_endpoint(&endpoint, crate::NavigationTarget::Pane(&pane), cx);
    }

    fn connection_dot(&self) -> AnyElement {
        if matches!(self.live.status, ConnectionStatus::StartingDaemon) {
            crate::motion::repeating(
                div()
                    .size(px(8.))
                    .flex_none()
                    .rounded_full()
                    .bg(rgb(self.theme.ink(self.theme.palette[3]))),
                crate::power::effects(),
                "daemon-starting-loader",
                Duration::from_secs(1),
                0.5,
                |dot, delta| dot.opacity(0.3 + 0.7 * (delta * std::f32::consts::PI).sin()),
            )
        } else {
            div()
                .size(px(6.))
                .flex_none()
                .rounded_full()
                .bg(rgb(self.theme.ink(self.theme.palette[1])))
                .into_any_element()
        }
    }

    /// Lets an `UntilAgentsFinish` hold go once no window's agents work.
    pub(crate) fn observe_agent_work(&self, window: &Window, cx: &mut Context<Self>) {
        let work = crate::caffeine::Work::of(
            self.endpoints
                .iter()
                .filter(|endpoint| endpoint.enabled)
                .map(|endpoint| {
                    endpoint
                        .live
                        .snapshot
                        .as_deref()
                        .filter(|_| endpoint.live.status.is_connected())
                }),
        );
        let report = Self::caffeine_report(cx);
        crate::caffeine::observe(window.window_handle().window_id(), work, cx, report);
    }

    /// Shows a keep-awake failure in this window, if it is still open.
    fn caffeine_report(cx: &Context<Self>) -> impl FnOnce(crate::Error, &mut App) + 'static {
        let view = cx.entity().downgrade();
        move |error, cx| {
            let flash = super::Flash::warning(error.to_string());
            let _ = view.update(cx, |this, cx| this.show_flash(flash, cx));
        }
    }

    /// Hidden by `keep_awake = false` only while off: the cup is the one
    /// way to let the display sleep again. A click holds until clicked again;
    /// a right-click holds until every agent finishes.
    /// One of the buttons `[status_bar] order` places, when it shows.
    fn status_slot(
        &self,
        slot: Slot,
        items: StatusBar,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let button = match slot {
            Slot::KeepAwake => self.caffeine_button(items.keep_awake, cx)?,
            Slot::Theme if items.theme.shown() => self
                .status_button(
                    "status-theme",
                    glyph("icons/theme.svg", self.icon_tint(4, self.theme.foreground)),
                    self.theme_label(cx),
                    items.theme,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_theme_settings(window, cx))),
            Slot::Shortcuts if items.shortcuts.shown() => self
                .status_button(
                    "status-keybinds",
                    glyph("icons/keyboard.svg", self.icon_tint(6, self.theme.foreground)),
                    tr("Shortcuts"),
                    items.shortcuts,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_keybinds(window, cx))),
            Slot::ReportIssue if items.report_issue.shown() => self
                .status_button(
                    "report-issue",
                    self.issue_ring(),
                    tr("Report issue"),
                    items.report_issue,
                )
                .on_click(|_, _, cx| {
                    cx.open_url(&format!(
                        "https://github.com/thangvofastboy/OFA/issues/new?template=bug_report.yml&version={}",
                        APP_VERSION.replace('+', "%2B"),
                    ));
                }),
            Slot::Theme | Slot::Shortcuts | Slot::ReportIssue => return None,
        };
        Some(button.into_any_element())
    }

    fn caffeine_button(&self, shown: bool, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        use crate::caffeine::{Cup, Mode};
        let cup = crate::caffeine::cup(cx);
        if !shown && cup == Cup::Off {
            return None;
        }
        let (icon, color) = match cup {
            Cup::On(_) => ("icons/coffee-full.svg", self.theme.primary()),
            Cup::Pending => ("icons/coffee.svg", self.theme.muted),
            Cup::Off => ("icons/coffee.svg", self.icon_tint(3, self.theme.foreground)),
        };
        // A hold `ofa caffeine --for` timed counts down beside the cup.
        #[cfg(unix)]
        let left = crate::control::caffeine_time_left(cx).map(crate::caffeine::countdown);
        #[cfg(not(unix))]
        let left: Option<String> = None;
        let button = div()
            .id("status-caffeine")
            .debug_selector(|| "status-caffeine".into())
            .flex_none()
            .flex()
            .items_center()
            .px_2()
            .h_full()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(self.theme.active)))
            .child(div().relative().flex().child(glyph(icon, color)).when(
                cup == Cup::On(Mode::UntilAgentsFinish),
                // The dot marks a hold that ends on its own.
                |cup| {
                    cup.child(
                        div()
                            .id("status-caffeine-until-agents")
                            .debug_selector(|| "status-caffeine-until-agents".into())
                            .absolute()
                            .right(px(-1.))
                            .bottom(px(0.))
                            .size(px(6.))
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(self.theme.surface))
                            .bg(rgb(color)),
                    )
                },
            ))
            .when_some(left, |button, left| {
                button.gap_1().child(
                    div()
                        .debug_selector(|| "status-caffeine-left".into())
                        .text_color(rgb(color))
                        .child(left),
                )
            })
            .tooltip(self.hint(match cup {
                Cup::On(Mode::UntilAgentsFinish) => {
                    tr("Keeping the display awake until agents finish")
                }
                Cup::On(Mode::Indefinite) => {
                    tr("Keeping the display awake · Right-click: until agents finish")
                }
                Cup::Off | Cup::Pending => {
                    tr("Keep the display awake · Right-click: until agents finish")
                }
            }))
            .on_click(cx.listener(|_, _, _, cx| {
                let report = Self::caffeine_report(cx);
                crate::caffeine::toggle(cx, report);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                    let report = Self::caffeine_report(cx);
                    crate::caffeine::toggle_until_agents_finish(cx, report);
                }),
            );
        Some(button)
    }

    /// The report-issue button's ring, drawn rather than an SVG.
    /// The Claude Code session last used: its model, effort, advisor and context.
    fn render_claude_status(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let head = self.claude.head_label();
        let context =
            self.claude
                .context_label()
                .map(|label| match self.claude.context_percent() {
                    Some(used) => div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(crate::usage::meter(used, &self.theme))
                        .child(format!("{used:.0}%"))
                        .into_any_element(),
                    None => label.into_any_element(),
                });
        let profile = self.claude.profile().map(str::to_owned);
        if head.is_none() && context.is_none() && profile.is_none() {
            return None;
        }
        // Clicks go to the focused Claude agent; they do nothing for another.
        let clickable = self.focused_agent().is_some_and(has_model_picker);
        let part = |id: &'static str,
                    label: AnyElement,
                    hint: &'static str,
                    run: fn(&mut Self, &mut Context<Self>)| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex_none()
                .whitespace_nowrap()
                .px_1()
                .h_full()
                .flex()
                .items_center()
                .map(|part| self.status_pill(part))
                .child(label)
                .when(clickable, |part| {
                    part.cursor_pointer()
                        .hover(|s| s.bg(rgb(self.theme.active)))
                        .tooltip(self.hint(tr(hint)))
                        .on_click(cx.listener(move |this, _, _, cx| run(this, cx)))
                })
        };
        Some(
            div()
                .id("status-claude")
                .debug_selector(|| "status-claude".into())
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                .px_1()
                .text_color(rgb(self.theme.muted))
                .children(profile.map(|name| {
                    // A long profile name ends in an ellipsis rather than
                    // pushing the bar's other parts out of a narrow window.
                    div()
                        .id("status-claude-profile")
                        .debug_selector(|| "status-claude-profile".into())
                        .flex_none()
                        .max_w(px(PROFILE_WIDTH))
                        .truncate()
                        .px_1()
                        .text_color(rgb(self.theme.foreground))
                        .child(name)
                }))
                // `/model` also sets effort.
                .children(head.map(|label| {
                    part(
                        "status-claude-model",
                        label.into_any_element(),
                        "Change model",
                        |this, cx| this.open_agent_model_picker(cx),
                    )
                }))
                .children(context.map(|label| {
                    part(
                        "status-claude-context",
                        label,
                        "Show context details",
                        |this, cx| this.run_agent_command("/context", cx),
                    )
                }))
                .when(clickable, |bar| {
                    bar.child(part(
                        "status-claude-advisor",
                        tr("advisor").into_any_element(),
                        "Change advisor",
                        |this, cx| this.run_agent_command("/advisor", cx),
                    ))
                })
                .when(clickable && self.claude.context_label().is_some(), |bar| {
                    bar.child(part(
                        "status-claude-compact",
                        tr("compact").into_any_element(),
                        "Compact the conversation",
                        |this, cx| this.run_agent_command("/compact", cx),
                    ))
                }),
        )
    }

    /// A button icon's accent, or its plain color with `colorful_icons` off.
    pub(crate) fn icon_tint(&self, slot: usize, plain: u32) -> u32 {
        crate::icons::tint(self.config.colorful_icons, slot, plain)
    }

    fn issue_ring(&self) -> AnyElement {
        div()
            .size(px(12.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(rgb(self.icon_tint(5, self.theme.foreground)))
            .child(
                div()
                    .size(px(3.))
                    .rounded_full()
                    .bg(rgb(self.icon_tint(5, self.theme.foreground))),
            )
            .into_any_element()
    }

    /// A button with its name beside the icon, or the icon alone with the
    /// name in a tooltip. Labelled buttons yield their text to a crowded bar.
    fn status_button(
        &self,
        id: &'static str,
        icon: impl IntoElement,
        label: impl Into<SharedString>,
        style: Button,
    ) -> Stateful<Div> {
        let label = label.into();
        let button = div()
            .id(id)
            .debug_selector(move || id.into())
            .flex()
            .items_center()
            .gap(px(5.))
            .px_2()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(self.theme.active)))
            .child(icon);
        let button = match style {
            Button::Label => button
                .flex_shrink_1()
                .min_w(px(33.))
                .child(div().min_w_0().truncate().child(label)),
            Button::Icon | Button::Hidden => button.flex_none().h_full().tooltip(self.hint(label)),
        };
        self.status_pill(button)
    }

    /// The theme button's name for itself: the theme in use, so the bar
    /// says which one is chosen.
    pub(super) fn theme_label(&self, cx: &App) -> String {
        let name =
            crate::config::ThemeName::side(&self.config.theme, crate::app::light_appearance(cx));
        let name = if name == "Follow Herdr" {
            tr("Follow Herdr")
        } else {
            name
        };
        trf("Theme: {}", &[&name])
    }

    pub(crate) fn hint(
        &self,
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let (foreground, surface) = (self.theme.foreground, self.theme.surface);
        let text = text.into();
        move |_, cx| {
            cx.new(|_| crate::usage::Hint {
                text: text.clone(),
                foreground,
                surface,
            })
            .into()
        }
    }
}

/// The agent's reported model, followed by its effort level when one is
/// reported too, or `None` when no model is reported.
pub(super) fn model_label(agent: &herdr_client::protocol::ClientShellAgent) -> Option<String> {
    let token = |key: &str| {
        agent
            .tokens
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    let model = token("model")?;
    Some(match token("effort") {
        Some(effort) => format!("{model} \u{b7} {effort}"),
        None => model.to_owned(),
    })
}

/// Whether typing `/model` in the agent opens its model picker. Only Claude's
/// is known; in another agent the text could be sent as a prompt.
pub(super) fn has_model_picker(agent: &herdr_client::protocol::ClientShellAgent) -> bool {
    agent.agent.as_deref() == Some("claude")
}

/// `command` and Enter. For `/model` this opens Claude's full picker; Alt+P
/// would keep an unsent prompt, but its picker hides the effort control in a
/// pane of fewer than about 40 rows.
fn command_input(command: &str) -> [herdr_client::protocol::ClientPaneInputEvent; 2] {
    [
        herdr_client::protocol::ClientPaneInputEvent::TextCommit(command.into()),
        crate::menu::enter_key(),
    ]
}

fn glyph(path: &'static str, color: u32) -> Svg {
    svg()
        .path(path)
        .size(px(STATUS_GLYPH))
        .flex_none()
        .text_color(crate::icons::tint_rgba(path, rgb(color)))
}
