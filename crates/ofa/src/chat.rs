//! Agents as a chat: with `interface = "app"`, or once switched by hand under
//! `"ide"`, the terminal area shows the focused tab's Claude Code agent as a
//! conversation instead of its terminal, read from the session Claude Code
//! writes on this machine, with a box that sends what you write to the
//! agent's pane as if typed there.
//!
//! The daemon names the agent in each pane but not its session, so the
//! session is the one Claude Code wrote last in the pane's directory. A
//! pane whose agent the app cannot read (another agent, one on an SSH host,
//! or none found yet) keeps its terminal, and any pane can be switched back
//! to its terminal for the session.
//!
//! Reading runs on the background executor every second while a chat
//! shows, from where the last read stopped; drawing only reads the rows it
//! prepared.

mod composer;
mod diff;
pub(crate) mod drafts;
mod question;
mod render;
mod transcript;

use crate::{HerdrWindow, icons::AgentIcon, release_notes};
use diff::Diff;
use gpui::{prelude::*, *};
use herdr_client::protocol::{AgentStatus, ClientPaneInputEvent};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use transcript::{Conversation, Message, Outcome};

/// How often a shown chat reads its session again.
const READ_EVERY: Duration = Duration::from_secs(1);
/// How often it looks for a newer session, as `/clear` starts one.
const LOCATE_EVERY: Duration = Duration::from_secs(3);
/// Chats kept; the one least recently shown goes first.
const MAX_CHATS: usize = 16;
/// Characters one message to the agent may hold.
const MAX_SEND: usize = 8_000;

/// A pane of one daemon boot, on one endpoint.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct Key {
    endpoint: String,
    boot: String,
    pane: String,
}

/// The agent a chat shows, as the snapshot describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    key: Key,
    cwd: String,
    status: AgentStatus,
    title: Option<String>,
}

/// One row of a chat, prepared off the drawing path.
#[derive(Debug)]
pub(crate) enum Row {
    User(String),
    Assistant(Rc<[release_notes::Line]>),
    Tool {
        name: String,
        detail: String,
        diff: Option<Diff>,
        outcome: Outcome,
        /// The message's number in the conversation, which keeps whether
        /// its diff is open across reads.
        seq: u64,
    },
    Note(String),
    /// Sent from here, not yet in the session.
    Sending(String),
}

/// What a read hands back: the conversation, and its rows if it changed.
type Read = (Conversation, Option<Vec<Prepared>>);

/// A row as the background read prepares it: the Markdown parsed, but
/// nothing shared with the UI thread yet.
enum Prepared {
    User(String),
    Assistant(Vec<release_notes::Line>),
    Tool {
        name: String,
        detail: String,
        diff: Option<Diff>,
        outcome: Outcome,
        seq: u64,
    },
    Note(String),
}

fn prepare(conversation: &Conversation) -> Vec<Prepared> {
    let first = conversation.first();
    conversation
        .messages()
        .zip(first..)
        .map(|(message, seq)| match message {
            Message::User(text) => Prepared::User(text.clone()),
            Message::Assistant(text) => Prepared::Assistant(release_notes::parse(text)),
            Message::Tool {
                name,
                detail,
                diff,
                outcome,
            } => Prepared::Tool {
                name: name.clone(),
                detail: detail.clone(),
                diff: diff.clone(),
                outcome: *outcome,
                seq,
            },
            Message::Note(text) => Prepared::Note(text.clone()),
        })
        .collect()
}

#[derive(Debug, Default)]
enum Session {
    /// Not looked for yet.
    #[default]
    Unknown,
    /// Claude Code wrote no session in the pane's directory.
    Missing,
    Found(PathBuf),
}

#[derive(Default)]
struct Chat {
    session: Session,
    /// Taken by a read while it runs.
    conversation: Option<Conversation>,
    rows: Vec<Row>,
    /// The tool rows whose diff is open, by their `seq`.
    expanded: HashSet<u64>,
    /// Messages sent from here that the session does not hold yet.
    sending: Vec<String>,
    read_at: Option<Instant>,
    located_at: Option<Instant>,
    locating: bool,
    shown_at: Option<Instant>,
}

impl Chat {
    fn take(&mut self, prepared: Vec<Prepared>) {
        let mut rows: Vec<Row> = prepared
            .into_iter()
            .map(|row| match row {
                Prepared::User(text) => Row::User(text),
                Prepared::Assistant(lines) => Row::Assistant(lines.into()),
                Prepared::Tool {
                    name,
                    detail,
                    diff,
                    outcome,
                    seq,
                } => Row::Tool {
                    name,
                    detail,
                    diff,
                    outcome,
                    seq,
                },
                Prepared::Note(text) => Row::Note(text),
            })
            .collect();
        // A sent message is done once the session holds it.
        self.sending.retain(|sent| {
            !rows
                .iter()
                .any(|row| matches!(row, Row::User(text) if text.trim() == sent.trim()))
        });
        rows.extend(self.sending.iter().cloned().map(Row::Sending));
        // Only rows still kept stay open, so the set stays bounded.
        self.expanded.retain(|open| {
            rows.iter()
                .any(|row| matches!(row, Row::Tool { seq, .. } if seq == open))
        });
        self.rows = rows;
    }
}

/// Every chat this window keeps, and the one it shows.
pub(crate) struct Chats {
    chats: HashMap<Key, Chat>,
    shown: Option<Target>,
    /// Panes switched by hand for the session: `true` to show as a chat,
    /// `false` to show the terminal. Others follow the interface's default.
    wants_chat: HashMap<Key, bool>,
    /// Panes showing their terminal while their agent waits on a question;
    /// each comes back as a chat once the agent moves on.
    answering: HashSet<Key>,
    /// The menu a blocked chat's pane shows, as last read.
    question: Option<question::Question>,
    /// The pane screen a tap on the card last answered, so a second tap on
    /// the same screen does not press its keys twice.
    answered: Option<(Key, u64)>,
    /// The box messages are written in, made when a chat first shows.
    composer: Option<Entity<composer::Composer>>,
    /// Sends when the composer's Enter is pressed.
    _submit: Option<Subscription>,
    /// The chat the composer's text is the draft of.
    draft: Option<drafts::Held>,
    /// The panes holding a draft as last seen, which the sidebar marks.
    marks: Arc<drafts::Marks>,
    pub(crate) list: ListState,
    /// The rows `list` was last told about.
    listed: Option<(Key, usize)>,
    /// Where sessions are looked for instead of the home directory; tests
    /// set it, so no test changes the process's environment.
    home: Option<PathBuf>,
}

impl Default for Chats {
    fn default() -> Self {
        Self {
            chats: HashMap::new(),
            shown: None,
            wants_chat: HashMap::new(),
            answering: HashSet::new(),
            question: None,
            answered: None,
            composer: None,
            _submit: None,
            draft: None,
            marks: Arc::default(),
            list: ListState::new(0, ListAlignment::Bottom, px(400.)),
            listed: None,
            home: None,
        }
    }
}

impl HerdrWindow {
    /// The agent the focused tab shows as a chat, if any: the focused pane
    /// when it runs Claude Code, else the tab's first pane that does, on
    /// this machine, wanting a chat, and not answering in its terminal.
    fn chat_target(&self) -> Option<Target> {
        let (target, answering) = self.claude_target()?;
        (!answering && self.shows_chat(&target.key)).then_some(target)
    }

    /// Whether `key`'s pane shows as a chat: as switched by hand, else as the
    /// interface opens Claude Code panes.
    fn shows_chat(&self, key: &Key) -> bool {
        self.chats
            .wants_chat
            .get(key)
            .copied()
            .unwrap_or(self.config.interface.chat_by_default())
    }

    /// The focused tab's Claude Code agent under the app's chrome, and whether
    /// it shows its terminal to answer a question.
    fn claude_target(&self) -> Option<(Target, bool)> {
        if !self.config.interface.is_app() || self.selected_is_remote() {
            return None;
        }
        let snapshot = self
            .live
            .snapshot
            .as_deref()
            .filter(|_| self.live.status.is_connected())?;
        let tab = self.focused_herdr_tab()?;
        let claude = |agent: &&herdr_client::protocol::ClientShellAgent| {
            agent.tab_id == tab
                && AgentIcon::from_identity(agent.agent.as_deref()) == AgentIcon::Claude
        };
        let agent = snapshot
            .agents
            .iter()
            .filter(claude)
            .find(|agent| Some(agent.pane_id.as_str()) == snapshot.focused_pane_id.as_deref())
            .or_else(|| snapshot.agents.iter().find(claude))?;
        let pane = snapshot
            .panes
            .iter()
            .find(|pane| pane.pane_id == agent.pane_id)?;
        let cwd = pane.foreground_cwd.clone().or_else(|| pane.cwd.clone())?;
        let key = Key {
            endpoint: self.endpoints[self.selected_endpoint].id.clone(),
            boot: snapshot.boot_id.clone(),
            pane: agent.pane_id.clone(),
        };
        let answering =
            self.chats.answering.contains(&key) && agent.agent_status == AgentStatus::Blocked;
        let target = Target {
            key,
            cwd,
            status: agent.agent_status,
            title: agent.title.clone().or_else(|| agent.name.clone()),
        };
        Some((target, answering))
    }

    /// The chat the terminal area shows instead of the terminal, once its
    /// session is found.
    pub(crate) fn shown_chat(&self) -> Option<&Target> {
        let target = self.chats.shown.as_ref()?;
        let chat = self.chats.chats.get(&target.key)?;
        matches!(chat.session, Session::Found(_)).then_some(target)
    }

    /// Runs every window tick: follows the focused tab's agent, looks for
    /// its session, and reads what it wrote since.
    pub(crate) fn poll_chats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // An answered question brings its chat back.
        if let Some(snapshot) = self.live.snapshot.clone() {
            self.chats.answering.retain(|key| {
                snapshot.boot_id == key.boot
                    && snapshot.agents.iter().any(|agent| {
                        agent.pane_id == key.pane && agent.agent_status == AgentStatus::Blocked
                    })
            });
        }
        let target = self.chat_target();
        if target != self.chats.shown {
            let opened = target.as_ref().is_some_and(|target| {
                self.chats
                    .shown
                    .as_ref()
                    .is_none_or(|shown| shown.key != target.key)
            });
            let closed = target.is_none() && self.chats.shown.is_some();
            self.chats.shown = target;
            if opened {
                self.chats.listed = None;
                self.focus_composer(window, cx);
            }
            // The composer is no longer drawn: the keyboard goes back to the
            // terminal, unless something else took it meanwhile.
            let composing = self
                .chats
                .composer
                .as_ref()
                .is_some_and(|composer| composer.read(cx).focus.is_focused(window));
            if closed && composing {
                window.focus(&self.focus, cx);
            }
            cx.notify();
        }
        self.sync_chat_draft(cx);
        if self.sync_chat_question() {
            cx.notify();
        }
        let Some(target) = self.chats.shown.clone() else {
            return;
        };
        let now = Instant::now();
        let chat = self.chats.chats.entry(target.key.clone()).or_default();
        chat.shown_at = Some(now);
        let locate = !chat.locating
            && chat
                .located_at
                .is_none_or(|at| now.duration_since(at) >= LOCATE_EVERY);
        let read = matches!(chat.session, Session::Found(_))
            && chat.conversation.is_some()
            && chat
                .read_at
                .is_none_or(|at| now.duration_since(at) >= READ_EVERY);
        if locate {
            chat.locating = true;
            chat.located_at = Some(now);
            self.locate_chat(target.key.clone(), target.cwd.clone(), cx);
        }
        if read {
            self.read_chat(target.key.clone(), cx);
        }
        self.forget_old_chats();
    }

    fn forget_old_chats(&mut self) {
        while self.chats.chats.len() > MAX_CHATS {
            let shown = self.chats.shown.as_ref().map(|target| &target.key);
            let oldest = self
                .chats
                .chats
                .iter()
                .filter(|(key, _)| Some(*key) != shown)
                .min_by_key(|(_, chat)| chat.shown_at)
                .map(|(key, _)| key.clone());
            match oldest {
                Some(key) => self.chats.chats.remove(&key),
                None => return,
            };
        }
    }

    /// Looks for the newest session in `cwd` off the UI thread; a newer one
    /// than the chat reads, as `/clear` starts, replaces it.
    fn locate_chat(&mut self, key: Key, cwd: String, cx: &mut Context<Self>) {
        let home = self.chats.home.clone();
        let found = cx.background_executor().spawn(async move {
            let home = home.or_else(|| crate::config::home().ok())?;
            transcript::newest_session(&home, &cwd)
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                let Some(chat) = this.chats.chats.get_mut(&key) else {
                    return;
                };
                chat.locating = false;
                match found {
                    Some(path) => {
                        let same = matches!(&chat.session, Session::Found(known) if *known == path);
                        if !same {
                            chat.session = Session::Found(path.clone());
                            chat.conversation = Some(Conversation::new(path));
                            chat.rows.clear();
                            // The new session numbers its messages from the start.
                            chat.expanded.clear();
                            chat.read_at = None;
                            this.chats.listed = None;
                        }
                    }
                    None => chat.session = Session::Missing,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn read_chat(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(chat) = self.chats.chats.get_mut(&key) else {
            return;
        };
        let Some(mut conversation) = chat.conversation.take() else {
            return;
        };
        chat.read_at = Some(Instant::now());
        let read = cx.background_executor().spawn(async move {
            let changed = conversation.read().unwrap_or(false);
            let rows = changed.then(|| prepare(&conversation));
            (conversation, rows)
        });
        cx.spawn(async move |this, cx| {
            let (conversation, rows): Read = read.await;
            let _ = this.update(cx, |this, cx| {
                let Some(chat) = this.chats.chats.get_mut(&key) else {
                    return;
                };
                // A newer session replaced this one while it was read.
                if !matches!(&chat.session, Session::Found(path) if path == conversation.path()) {
                    return;
                }
                chat.conversation = Some(conversation);
                if let Some(rows) = rows {
                    chat.take(rows);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn composer(&mut self, cx: &mut Context<Self>) -> Entity<composer::Composer> {
        if let Some(composer) = &self.chats.composer {
            return composer.clone();
        }
        let composer = cx.new(|cx| {
            let mut input = composer::Composer::new(cx);
            input.set_placeholder(
                crate::i18n::tr("Message the agent (Shift-Enter for a new line)"),
                cx,
            );
            input
        });
        self.chats._submit = Some(
            cx.subscribe(&composer, |this, _, _: &composer::Submit, cx| {
                this.send_chat(cx);
            }),
        );
        self.chats.composer = Some(composer.clone());
        composer
    }

    fn focus_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let composer = self.composer(cx);
        let focus = composer.read(cx).focus.clone();
        window.focus(&focus, cx);
    }

    /// Types what the composer holds into the shown agent's pane, then
    /// Enter. No message is sent while the agent waits on a question of its
    /// own: the text answers the card's typed choice, if it has one.
    fn send_chat(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.chats.shown.clone() else {
            return;
        };
        let Some(composer) = self.chats.composer.clone() else {
            return;
        };
        let text: String = composer
            .read(cx)
            .text()
            .chars()
            .filter(|c| !crate::notifications::unsafe_char(*c))
            .take(MAX_SEND)
            .collect();
        if text.trim().is_empty() {
            return;
        }
        if target.status == AgentStatus::Blocked {
            // Enter under the question card answers its choice that takes
            // words, as a click on it would; nothing goes as a message.
            if let Some(number) = self.typed_choice(&target) {
                self.answer_chat_question(number, cx);
            }
            return;
        }
        let Some(handle) = self.endpoints[self.selected_endpoint]
            .connection
            .handle
            .as_ref()
        else {
            self.show_flash(
                crate::window::Flash::warning(crate::Error::NotConnected.to_string()),
                cx,
            );
            return;
        };
        let sent = handle.send_input(
            &target.key.boot,
            &target.key.pane,
            [
                ClientPaneInputEvent::Paste(text.clone()),
                crate::menu::enter_key(),
            ],
        );
        match sent {
            Ok(()) => {
                composer.update(cx, |input, cx| input.clear(cx));
                self.sync_chat_draft(cx);
                if let Some(chat) = self.chats.chats.get_mut(&target.key) {
                    chat.sending.push(text.clone());
                    chat.rows.push(Row::Sending(text));
                    chat.read_at = None;
                }
            }
            Err(error) => {
                self.show_flash(crate::window::Flash::warning(error.to_string()), cx);
            }
        }
        cx.notify();
    }

    /// Shows the agent's terminal until it stops waiting on its question.
    fn answer_in_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.chats.shown.take() {
            self.chats.answering.insert(target.key);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The focused tab's agent this window shows as its terminal by choice,
    /// which a button over the terminal turns back into a chat.
    fn chat_left(&self) -> Option<Key> {
        if self.chats.shown.is_some() {
            return None;
        }
        let (target, answering) = self.claude_target()?;
        (!answering && !self.shows_chat(&target.key)).then_some(target.key)
    }

    /// Shows the shown chat's pane as its terminal again, for the session.
    fn show_chat_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.chats.shown.take() {
            self.chats.wants_chat.insert(target.key, false);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
