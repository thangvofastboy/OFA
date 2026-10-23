//! The SSH hosts tab: the saved hosts, a form to add or edit one, and connect,
//! which types the host's `ssh` line into a new tab. Passwords stay in the
//! keyring; the list is written to the state directory. Disk and keyring work
//! runs on the background executor.
mod render;

use super::{Flash, HerdrWindow, claude_tab::TypedLaunch};
use crate::browser::{Location, Scope, Store, TabId};
use crate::i18n::tr;
use crate::search_input::SearchInput;
use crate::ssh_hosts::{self, Auth, Host};
use gpui::{prelude::*, *};
use herdr_client::ConnectTarget;
use secrecy::SecretString;
use std::collections::HashSet;
use std::path::PathBuf;

/// The page's state: the saved hosts, the form open on one, and the tabs
/// that connect to a host, which the tab strip marks.
#[derive(Default)]
pub(crate) struct HostsPage {
    hosts: Vec<Host>,
    loaded: bool,
    form: Option<Form>,
    /// The host whose delete waits for a second click.
    confirming: Option<String>,
    notice: Option<String>,
    remote: HashSet<String>,
}

impl HostsPage {
    pub(crate) fn mark_remote(&mut self, tab: String) {
        self.remote.insert(tab);
    }

    pub(crate) fn is_remote(&self, tab: &str) -> bool {
        self.remote.contains(tab)
    }
}

/// The add or edit form. `editing` is the host being changed, `None` for a
/// new one.
pub(super) struct Form {
    editing: Option<String>,
    auth: Auth,
    name: Entity<SearchInput>,
    user: Entity<SearchInput>,
    address: Entity<SearchInput>,
    port: Entity<SearchInput>,
    key: Entity<SearchInput>,
    password: Entity<SearchInput>,
}

impl Form {
    /// The host the fields describe, checked as `ssh` will use it.
    fn host(&self, cx: &App) -> ssh_hosts::Result<Host> {
        let port = self
            .port
            .read(cx)
            .text()
            .trim()
            .parse::<u16>()
            .map_err(|_| ssh_hosts::Error::Invalid { field: "port" })?;
        let auth = match &self.auth {
            Auth::Key { .. } => Auth::Key {
                path: PathBuf::from(self.key.read(cx).text().trim()),
            },
            other => other.clone(),
        };
        let host = Host {
            id: self.editing.clone().unwrap_or_else(ssh_hosts::new_id),
            name: self.name.read(cx).text().trim().to_owned(),
            user: self.user.read(cx).text().trim().to_owned(),
            address: self.address.read(cx).text().trim().to_owned(),
            port,
            auth,
        };
        host.validate()?;
        Ok(host)
    }

    /// The password typed, if any. Empty keeps a saved one when editing.
    fn password(&self, cx: &App) -> Option<SecretString> {
        let text = self.password.read(cx).text();
        (!text.is_empty()).then(|| SecretString::from(text.to_owned()))
    }
}

impl HerdrWindow {
    /// Opens the SSH hosts tab, or brings back the one already open.
    pub(crate) fn open_hosts_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((scope, workspace)) = self.browser_key() else {
            self.show_flash(Flash::warning(tr("Open a workspace first")), cx);
            return;
        };
        let existing = hosts_tab(cx, &scope, &workspace);
        let opened = existing.or_else(|| {
            Store::update(cx, |store| {
                store.open(scope, &workspace, Some(Location::SshHosts), None)
            })
        });
        let Some(id) = opened else {
            self.show_flash(Flash::warning(tr("Too many tabs are open")), cx);
            return;
        };
        self.dismiss_menu(window, cx);
        self.load_hosts(cx);
        self.show_browser_tab(id, window, cx);
        cx.notify();
    }

    /// Reads the saved list once, in the background.
    fn load_hosts(&mut self, cx: &mut Context<Self>) {
        if self.hosts.loaded {
            return;
        }
        self.hosts.loaded = true;
        let Some(path) = ssh_hosts::state_path() else {
            self.hosts.notice = Some(tr("This machine has no state folder for SSH hosts").into());
            return;
        };
        self.off_thread(
            cx,
            move || ssh_hosts::load(&path),
            |this, result, cx| {
                match result {
                    Ok(hosts) => this.hosts.hosts = hosts,
                    Err(error) => this.hosts.notice = Some(error.to_string()),
                }
                cx.notify();
            },
        );
    }

    /// Runs `work` on the background executor, then `done` on the window.
    fn off_thread<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let value = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update(cx, |this, cx| done(this, value, cx));
        })
        .detach();
    }

    /// Opens the form empty, or on `id` to change that host.
    pub(super) fn hosts_form(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let host = id
            .as_ref()
            .and_then(|id| self.hosts.hosts.iter().find(|host| &host.id == id))
            .cloned();
        let field = |cx: &mut Context<Self>, text: &str, masked: bool| {
            let input = cx.new(SearchInput::new);
            input.update(cx, |input, cx| {
                input.set_text_selected(text, cx);
                input.set_masked(masked, cx);
            });
            input
        };
        let (auth, values) = match &host {
            Some(host) => (
                host.auth.clone(),
                (
                    host.name.clone(),
                    host.user.clone(),
                    host.address.clone(),
                    host.port.to_string(),
                    match &host.auth {
                        Auth::Key { path } => path.display().to_string(),
                        _ => String::new(),
                    },
                ),
            ),
            None => (
                Auth::Agent,
                (
                    String::new(),
                    String::new(),
                    String::new(),
                    "22".into(),
                    String::new(),
                ),
            ),
        };
        self.hosts.confirming = None;
        self.hosts.notice = None;
        self.hosts.form = Some(Form {
            editing: host.map(|host| host.id),
            auth,
            name: field(cx, &values.0, false),
            user: field(cx, &values.1, false),
            address: field(cx, &values.2, false),
            port: field(cx, &values.3, false),
            key: field(cx, &values.4, false),
            password: field(cx, "", true),
        });
        cx.notify();
    }

    pub(super) fn hosts_set_auth(&mut self, auth: Auth, cx: &mut Context<Self>) {
        if let Some(form) = self.hosts.form.as_mut() {
            form.auth = auth;
        }
        cx.notify();
    }

    pub(super) fn hosts_cancel(&mut self, cx: &mut Context<Self>) {
        self.hosts.form = None;
        cx.notify();
    }

    /// Checks the form, then saves the host, its password, and the list.
    pub(super) fn hosts_save(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.hosts.form.as_ref() else {
            return;
        };
        let host = match form.host(cx) {
            Ok(host) => host,
            Err(error) => {
                self.hosts.notice = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let password = form.password(cx);
        if form.editing.is_none() && host.auth == Auth::Password && password.is_none() {
            self.hosts.notice = Some(tr("Type the password for this host").into());
            cx.notify();
            return;
        }
        let Some(path) = ssh_hosts::state_path() else {
            self.hosts.notice = Some(tr("This machine has no state folder for SSH hosts").into());
            cx.notify();
            return;
        };
        match self
            .hosts
            .hosts
            .iter_mut()
            .find(|saved| saved.id == host.id)
        {
            Some(saved) => *saved = host.clone(),
            None => self.hosts.hosts.push(host.clone()),
        }
        self.hosts.form = None;
        self.hosts.notice = None;
        let snapshot = self.hosts.hosts.clone();
        let forget = host.auth != Auth::Password;
        let id = host.id.clone();
        self.off_thread(
            cx,
            move || -> ssh_hosts::Result<()> {
                match &password {
                    Some(password) => ssh_hosts::save_password(&id, password)?,
                    None if forget => ssh_hosts::forget_password(&id)?,
                    None => {}
                }
                ssh_hosts::save(&path, &snapshot)
            },
            |this, result, cx| {
                if let Err(error) = result {
                    this.hosts.notice = Some(error.to_string());
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// The first click asks to confirm; the second removes the host and its
    /// saved password.
    pub(super) fn hosts_delete(&mut self, id: String, cx: &mut Context<Self>) {
        if self.hosts.confirming.as_deref() != Some(id.as_str()) {
            self.hosts.confirming = Some(id);
            cx.notify();
            return;
        }
        self.hosts.confirming = None;
        self.hosts.hosts.retain(|host| host.id != id);
        let Some(path) = ssh_hosts::state_path() else {
            return;
        };
        let snapshot = self.hosts.hosts.clone();
        self.off_thread(
            cx,
            move || -> ssh_hosts::Result<()> {
                let forgot = ssh_hosts::forget_password(&id);
                let saved = ssh_hosts::save(&path, &snapshot);
                forgot.and(saved)
            },
            |this, result, cx| {
                if let Err(error) = result {
                    this.hosts.notice = Some(error.to_string());
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Opens a tab running the host's `ssh` line. The password, if the host
    /// uses one, is read from the keyring on the background executor.
    pub(super) fn hosts_connect(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(host) = self.hosts.hosts.iter().find(|host| host.id == id).cloned() else {
            return;
        };
        let local = matches!(
            self.endpoints[self.selected_endpoint].connection.target,
            ConnectTarget::Local | ConnectTarget::Session { .. }
        );
        if !local {
            self.show_flash(
                Flash::warning(tr("SSH hosts open from a Herdr on this machine")),
                cx,
            );
            return;
        }
        let Some(dir) = crate::preferences::state_dir() else {
            self.show_flash(Flash::warning(tr("This machine has no state folder")), cx);
            return;
        };
        let label = host.name.clone();
        self.off_thread(
            cx,
            move || -> ssh_hosts::Result<ssh_hosts::Launch> {
                let password = match host.auth {
                    Auth::Password => Some(ssh_hosts::read_password(&host.id)?),
                    _ => None,
                };
                ssh_hosts::launch_for(&host, password.as_ref(), &dir)
            },
            move |this, result, cx| match result {
                Ok(launch) => this.start_typed_tab(
                    TypedLaunch {
                        label,
                        line: launch.command,
                        remote: true,
                        secret: launch.secret,
                    },
                    cx,
                ),
                Err(error) => this.show_flash(Flash::warning(error.to_string()), cx),
            },
        );
    }
}

/// The workspace's SSH hosts tab, if it is open.
fn hosts_tab(cx: &App, scope: &Scope, workspace: &str) -> Option<TabId> {
    cx.try_global::<Store>().and_then(|store| {
        store
            .in_workspace(scope, workspace)
            .find(|tab| matches!(tab.location, Some(Location::SshHosts)))
            .map(|tab| tab.id)
    })
}
