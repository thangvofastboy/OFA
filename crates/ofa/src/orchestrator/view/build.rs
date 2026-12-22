//! Making the orchestrator view: the full one an orchestrator tab or window
//! hosts, or the tasks-only one the Tasks tab hosts, which starts no GitHub
//! worker, draws no sub-tab bar and stays on its Tasks screen.

use super::{
    Look, OrchestratorView, PREVIEW_DEFAULT, conversation, linear_bar, markdown, quality,
    rows::{Filters, Sort, Tab},
    tasks, timeline,
};
use crate::i18n::tr;
use crate::orchestrator::{Error, Request, Service, Snapshot};
use crate::search_input::{self, SearchInput};
use crate::skill_library::Selection;
use gpui::{prelude::*, *};
use std::{
    collections::HashSet,
    sync::{Arc, atomic::AtomicBool},
};

impl OrchestratorView {
    pub(super) fn build(
        request: Request,
        look: Look,
        tasks_only: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(tr("Filter: title, id, author, label, body\u{2026}"), cx);
            input.set_frameless(cx);
            input.set_appearance(look.ui.clone(), look.theme.clone(), cx);
            input
        });
        let files_filter = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(tr("Filter files by name\u{2026}"), cx);
            input.set_frameless(cx);
            input.set_appearance(look.ui.clone(), look.theme.clone(), cx);
            input
        });
        let files_subscription =
            cx.subscribe(&files_filter, |_, _, _: &search_input::Changed, cx| {
                cx.notify();
            });
        let subscription = cx.subscribe(&search, |this, search, _: &search_input::Changed, cx| {
            this.query = search.read(cx).text().to_owned();
            this.refresh_rows();
            cx.notify();
        });
        let message = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(tr("Send a message to the agent\u{2026}"), cx);
            input.set_appearance(look.ui.clone(), look.theme.clone(), cx);
            input
        });
        let comment = cx.new(|cx| {
            let mut input = SearchInput::new(cx);
            input.set_placeholder(tr("Leave a comment\u{2026}"), cx);
            input.set_appearance(look.ui.clone(), look.theme.clone(), cx);
            input
        });
        // A Tasks tab lists the ledger, not GitHub: it starts no worker, and
        // reads the repository the start dialog needs once, here.
        let (service, error) = if tasks_only {
            read_repo(&request, cx);
            (None, None)
        } else {
            match Service::start(request.clone()) {
                Ok(service) => (Some(service), None),
                Err(error) => (None, Some(Arc::new(Error::Worker(error)))),
            }
        };
        let snapshot = Snapshot {
            error,
            ..Snapshot::default()
        };
        let mut linear_ui = linear_bar::State::default();
        linear_ui.seed_from_config();
        Self {
            service,
            request,
            snapshot,
            look,
            live: Arc::default(),
            live_branches: Arc::default(),
            recorded_runs: Arc::default(),
            login: None,
            tab: if tasks_only {
                Tab::Tasks
            } else {
                Tab::default()
            },
            sort: Sort::default(),
            sort_open: false,
            filters: Filters::default(),
            mine: false,
            active_runs: false,
            collapsed: HashSet::new(),
            search,
            query: String::new(),
            selected: None,
            detail: None,
            preview_open: true,
            preview_width: PREVIEW_DEFAULT,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            page: 0,
            page_basis: None,
            board: Vec::new(),
            companies: None,
            notes: None,
            databases: None,
            files: None,
            kubernetes: Default::default(),
            argocd: Default::default(),
            grafana: Default::default(),
            security: Default::default(),
            right_bar: Default::default(),
            visible: false,
            files_error: None,
            files_loading: false,
            files_changed_only: false,
            files_filter,
            ready_labels: vec!["ready".to_owned()],
            skills: Selection::default(),
            seen: Default::default(),
            seen_repo: None,
            lessons: Vec::new(),
            lesson_panel: Default::default(),
            unread_only: false,
            skills_error: None,
            skills_open: None,
            issue_rows: Vec::new(),
            pull_request_rows: Vec::new(),
            run_lines: Vec::new(),
            stand_ins: Vec::new(),
            description: markdown::Markdown::default(),
            preview_markdown: markdown::Markdown::default(),
            dialog: None,
            confirm: None,
            notice: None,
            message,
            pr: crate::pr_actions::Actions::default(),
            comment,
            conversation: conversation::Rows::default(),
            avatars: conversation::Avatars::default(),
            merge_open: false,
            hosts: Arc::default(),
            detached: false,
            tasks_only,
            timeline: timeline::Timeline::default(),
            routine: None,
            quality: quality::Quality::default(),
            linear_create: None,
            linear_seq: 0,
            linear_waiting: None,
            linear_draft: None,
            linear_search: None,
            linear_ui,
            tasks: tasks::Panel::default(),
            _subscriptions: vec![subscription, files_subscription],
        }
    }
}

/// Reads the repository holding `request`'s checkout on the background
/// executor, as the worker a tasks-only view skips would; a failure shows in
/// the view's banner.
fn read_repo(request: &Request, cx: &mut Context<OrchestratorView>) {
    let target = request.target.clone();
    let checkout = request.checkout.clone();
    let read = cx.background_executor().spawn(async move {
        crate::teleport::Host::new(&target)
            .map_err(|_| Error::UnsupportedHost)
            .and_then(|host| {
                super::super::repo::detect(&target, &host, &checkout, &AtomicBool::new(false))
            })
    });
    cx.spawn(async move |this, cx| {
        let found = read.await;
        let _ = this.update(cx, |this, cx| match found {
            Ok(info) => {
                this.snapshot.repo = Some(info);
                cx.notify();
            }
            Err(error) => this.report(error, cx),
        });
    })
    .detach();
}
