//! The claude-swap profile controls of the Tasks tab, headless: the start
//! dialog's picker and chips, the limits dialog's change line, Approve as,
//! Re-run as, the Profile fact and the Change profile dialog. Profiles are
//! handed to the view; nothing reaches `herdr`, claude-swap or the engine.
#![allow(clippy::expect_used)]
use super::tasks::{task, view};
use crate::ledger::{Limits, Reason, Task, TaskState};
use crate::orchestrator::view::{
    OrchestratorView, TaskStartPrefill,
    rows::Tab,
    tasks::{
        Loaded,
        limits::changes,
        profiles::{self, ProfileRow},
        switch,
        tree::Tree,
    },
};
use crate::tasks::{Error, ProfilePick};
use crate::teleport::AgentKind;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use herdr_client::ConnectTarget;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

fn limits(allowed: &[&str]) -> Limits {
    Limits {
        max_running: 3,
        max_total: 12,
        max_depth: 2,
        allowed_kinds: vec!["claude".into()],
        allowed_profiles: allowed.iter().map(|name| (*name).to_owned()).collect(),
        budget_micro_usd: None,
    }
}

/// `alt` is disabled; `work` has its use cached.
fn rows() -> Vec<ProfileRow> {
    vec![
        ProfileRow {
            disabled: true,
            name: "alt".into(),
            ..ProfileRow::default()
        },
        ProfileRow {
            five_hour: Some(40.),
            name: "work".into(),
            seven_day: Some(12.),
            ..ProfileRow::default()
        },
        ProfileRow {
            name: "spare".into(),
            ..ProfileRow::default()
        },
    ]
}

/// Hands `tasks` under a tree allowing `allowed` to the view as a finished
/// read listing `profiles`, on the Tasks tab.
fn show(
    view: &Entity<OrchestratorView>,
    cx: &mut VisualTestContext,
    tasks: Vec<Task>,
    allowed: &[&str],
    profiles: Vec<ProfileRow>,
) {
    cx.simulate_resize(size(px(1400.), px(1400.)));
    view.update(cx, |view, cx| {
        view.tab = Tab::Tasks;
        view.tasks.config = Some(crate::config::Tasks::default());
        let asked = view.tasks_ask(cx);
        let loaded = Loaded {
            // The defaults allow any, so a prefilled list shows.
            defaults: Some(limits(&[])),
            profiles,
            roles: BTreeMap::new(),
            trees: vec![Tree {
                limits: Some(limits(allowed)),
                tasks,
            }],
        };
        assert!(view.tasks_answer(asked, Ok(loaded), cx));
    });
    cx.run_until_parked();
}

fn shown(cx: &mut VisualTestContext, selector: String) -> bool {
    cx.debug_bounds(selector.leak()).is_some()
}

/// A running Claude sub-task of this computer, launched in a pane.
fn running(id: i64) -> Task {
    let mut task = task(id, Some(1), TaskState::Running);
    task.pane = Some(format!("p{id}"));
    task.launch_profile = Some("work".into());
    task
}

#[test]
fn the_profile_fact_says_whether_it_was_asked_or_picked() {
    let mut task = task(2, Some(1), TaskState::Running);
    assert_eq!(profiles::fact(&task), None);
    task.launch_profile = Some("alt".into());
    assert_eq!(profiles::fact(&task).as_deref(), Some("alt (picked)"));
    task.profile = Some("alt".into());
    assert_eq!(profiles::fact(&task).as_deref(), Some("alt (asked)"));
    task.launch_profile = None;
    task.profile = Some("spare".into());
    assert_eq!(
        profiles::fact(&task).as_deref(),
        Some("spare (asked; not started under it)")
    );
}

#[test]
fn only_a_local_claude_supervisor_sends_its_pick() {
    let named = ProfilePick::Named("work".into());
    assert_eq!(
        profiles::start_pick(AgentKind::Claude, true, true, &named),
        Some(named.clone())
    );
    assert_eq!(
        profiles::start_pick(AgentKind::Codex, true, true, &named),
        None
    );
    assert_eq!(
        profiles::start_pick(AgentKind::Claude, false, true, &named),
        None
    );
    assert_eq!(
        profiles::start_pick(AgentKind::Claude, true, false, &named),
        None
    );
}

#[test]
fn profiles_apply_only_to_claude_on_this_computer() {
    let mut task = task(2, Some(1), TaskState::Running);
    assert!(profiles::applies(&task));
    task.kind = "codex".into();
    assert!(!profiles::applies(&task));
    task.kind = "claude".into();
    task.host = Some("box".into());
    assert!(!profiles::applies(&task));
}

#[test]
fn the_limits_change_lists_profiles_as_an_exact_set() {
    let was = limits(&["work", "alt"]);
    let same = limits(&["alt", "work", "work"]);
    assert!(changes(&was, &same).is_empty());
    let any = limits(&[]);
    assert!(
        changes(&was, &any).contains(&(
            "Profiles sub-agents may use",
            "alt, work \u{2192} any".to_owned()
        )),
        "{:?}",
        changes(&was, &any)
    );
    // claude-swap's names are file names: case makes another profile.
    assert!(!changes(&limits(&["work"]), &limits(&["Work"])).is_empty());
    assert!(any.raises(&was), "widening to any is a raise");
    assert!(!was.raises(&any), "narrowing from any is not");
}

#[test]
fn a_pick_outside_the_list_is_told() {
    let named = ProfilePick::Named("spare".into());
    assert!(profiles::outside(&named, Some(&limits(&["work"]))));
    assert!(!profiles::outside(&named, Some(&limits(&[]))));
    assert!(!profiles::outside(&named, Some(&limits(&["spare"]))));
    assert!(!profiles::outside(
        &ProfilePick::Auto,
        Some(&limits(&["work"]))
    ));
}

#[test]
fn the_read_keeps_names_and_the_disabled_flag_only() {
    let home = tempfile::tempdir().unwrap();
    let dir = crate::claude_swap::profiles_dir(home.path());
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["work", "alt"] {
        std::fs::write(dir.join(format!("{name}.json")), "{}").unwrap();
    }
    std::fs::write(dir.join(".disabled.json"), r#"["alt"]"#).unwrap();
    let read = profiles::read(Some(home.path()));
    let names: Vec<(&str, bool)> = read
        .iter()
        .map(|row| (row.name.as_str(), row.disabled))
        .collect();
    assert_eq!(names, [("alt", true), ("work", false)]);
    assert!(profiles::read(None).is_empty());
}

#[gpui::test]
fn the_start_dialog_offers_profiles_to_a_local_claude_supervisor(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    show(&view, cx, Vec::new(), &[], rows());
    view.update(cx, |view, cx| {
        view.open_task_start(
            TaskStartPrefill {
                goal: "Ship".into(),
                ..TaskStartPrefill::default()
            },
            cx,
        );
        // The read the dialog asks for is answered here instead.
        let asked = view.tasks_ask(cx);
        let loaded = view.tasks.loaded.clone();
        view.tasks_answer(asked, Ok(loaded), cx);
    });
    cx.run_until_parked();
    // A test run inside a Herdr pane on a socket has no local target.
    let local = matches!(
        OrchestratorView::pin_task_target(&ConnectTarget::Local, |name| std::env::var_os(name)),
        Some(ConnectTarget::Local | ConnectTarget::Session { .. })
    );
    assert_eq!(shown(cx, "task-start-profile".into()), local);
    assert_eq!(shown(cx, "task-start-profile-work".into()), local);
    // A disabled profile is shown greyed, never as a choice or a chip.
    assert!(!shown(cx, "task-start-profile-alt".into()));
    assert!(!shown(cx, "task-allow-profile-alt".into()));
    let chip = cx
        .debug_bounds("task-allow-profile-work")
        .expect("an enabled profile's chip");
    cx.simulate_click(chip.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        let dialog = view.tasks.start.as_mut().expect("the dialog");
        let limits = dialog.limits.as_ref().expect("its limits");
        assert_eq!(limits.allowed_profiles, ["work"]);
        assert_eq!(dialog.profile, ProfilePick::Auto);
        dialog.kind = AgentKind::Codex;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!shown(cx, "task-start-profile".into()), "Codex has none");
    assert!(
        shown(cx, "task-allow-profile-work".into()),
        "its sub-agents may still be Claude"
    );
}

#[gpui::test]
fn without_claude_swap_no_profile_control_shows(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let mut waiting = task(2, Some(1), TaskState::AwaitingApproval);
    waiting.reason = Some(Reason::KindNotAllowed);
    show(
        &view,
        cx,
        vec![task(1, None, TaskState::Running), waiting, running(3)],
        &[],
        Vec::new(),
    );
    assert!(shown(cx, "task-approve-2".into()));
    assert!(!shown(cx, "task-approve-as-2".into()));
    view.update(cx, |view, cx| {
        view.tasks.root = Some(1);
        view.tasks.selected = Some(3);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(shown(cx, "task-detail".into()));
    assert!(!shown(cx, "task-profile-3".into()));
    view.update(cx, |view, cx| {
        view.open_task_start(TaskStartPrefill::default(), cx);
    });
    cx.run_until_parked();
    assert!(!shown(cx, "task-start-profile".into()));
}

#[gpui::test]
fn an_approval_card_approves_as_a_picked_profile(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let mut asked = task(2, Some(1), TaskState::AwaitingApproval);
    asked.reason = Some(Reason::ProfileNotAllowed);
    asked.profile = Some("spare".into());
    let mut codex = task(3, Some(1), TaskState::AwaitingApproval);
    codex.kind = "codex".into();
    show(
        &view,
        cx,
        vec![task(1, None, TaskState::Running), asked, codex],
        &["work"],
        rows(),
    );
    assert!(!shown(cx, "task-approve-as-3".into()), "Codex has none");
    let menu = cx
        .debug_bounds("task-approve-as-2")
        .expect("Approve as on a Claude task");
    assert!(!shown(cx, "task-approve-profile-work".into()));
    cx.simulate_click(menu.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, _| assert_eq!(view.tasks.profile_menu, Some(2)));
    assert!(shown(cx, "task-approve-profile-auto".into()));
    assert!(shown(cx, "task-approve-profile-work".into()));
    assert!(!shown(cx, "task-approve-profile-alt".into()), "disabled");
}

#[gpui::test]
fn a_failed_sub_task_offers_re_run_as(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    show(
        &view,
        cx,
        vec![
            task(1, None, TaskState::Running),
            task(2, Some(1), TaskState::Failed),
        ],
        &[],
        rows(),
    );
    view.update(cx, |view, cx| {
        view.tasks.root = Some(1);
        view.tasks.selected = Some(2);
        cx.notify();
    });
    cx.run_until_parked();
    let menu = cx.debug_bounds("task-rerun-as-2").expect("Re-run as");
    cx.simulate_click(menu.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(shown(cx, "task-rerun-profile-work".into()));
    assert!(!shown(cx, "task-profile-2".into()), "it does not run");
}

#[gpui::test]
fn a_root_re_run_keeps_its_asked_profile_and_list(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let mut root = task(1, None, TaskState::Failed);
    root.profile = Some("work".into());
    show(&view, cx, vec![root], &["work", "spare"], rows());
    view.update(cx, |view, cx| {
        view.retry_task(1, cx);
        let dialog = view.tasks.start.as_ref().expect("the start dialog");
        assert_eq!(dialog.profile, ProfilePick::Named("work".into()));
        assert_eq!(
            dialog.limits.as_ref().expect("its limits").allowed_profiles,
            ["work", "spare"]
        );
    });
}

#[test]
fn only_a_running_local_claude_agent_changes_profile() {
    let ok = running(2);
    assert!(switch::refusal(&ok).is_none());
    let mut queued = ok.clone();
    queued.state = TaskState::Queued;
    assert!(matches!(
        switch::refusal(&queued),
        Some(Error::NotOpen { id: 2 })
    ));
    let mut unlaunched = ok.clone();
    unlaunched.pane = None;
    assert!(matches!(
        switch::refusal(&unlaunched),
        Some(Error::NotLaunched { id: 2 })
    ));
    let mut hosted = ok.clone();
    hosted.host = Some("box".into());
    assert!(matches!(
        switch::refusal(&hosted),
        Some(Error::OnHost { id: 2 })
    ));
    let mut codex = ok;
    codex.kind = "codex".into();
    assert!(matches!(
        switch::refusal(&codex),
        Some(Error::NotClaude { id: 2 })
    ));
}

#[gpui::test]
fn change_profile_confirms_before_restarting(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    show(
        &view,
        cx,
        vec![task(1, None, TaskState::Running), running(2)],
        &["work"],
        rows(),
    );
    view.update(cx, |view, cx| {
        view.tasks.root = Some(1);
        view.tasks.selected = Some(2);
        cx.notify();
    });
    cx.run_until_parked();
    let change = cx
        .debug_bounds("task-profile-2")
        .expect("Change profile on a running Claude task");
    cx.simulate_click(change.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(shown(cx, "task-switch-card".into()));
    // The profile it runs under is not offered again.
    assert!(!shown(cx, "task-switch-profile-work".into()));
    view.update(cx, |view, cx| {
        let dialog = view.tasks.switch.as_ref().expect("the dialog");
        assert_eq!((dialog.id, dialog.from.as_deref()), (2, Some("work")));
        // Nothing to confirm before a pick.
        view.submit_task_switch(cx);
        assert!(!view.tasks.switch.as_ref().expect("still open").switching);
    });
    let spare = cx
        .debug_bounds("task-switch-profile-spare")
        .expect("another profile");
    cx.simulate_click(spare.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, _| {
        let dialog = view.tasks.switch.as_ref().expect("the dialog");
        assert_eq!(dialog.pick, Some(ProfilePick::Named("spare".into())));
        assert!(!dialog.switching, "a pick is not a confirm");
    });
    assert!(shown(cx, "task-switch-go".into()));
}

#[gpui::test]
fn the_phone_can_open_the_dialog_but_not_confirm_it(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    show(
        &view,
        cx,
        vec![
            task(1, None, TaskState::Running),
            running(2),
            task(3, Some(1), TaskState::Queued),
        ],
        &[],
        rows(),
    );
    let answers = Rc::new(RefCell::new(Vec::new()));
    view.update(cx, |view, cx| {
        for id in [3, 2, 2] {
            let answers = answers.clone();
            view.open_task_profile_by_id(id, move |asked| answers.borrow_mut().push(asked), cx);
        }
        let dialog = view.tasks.switch.as_ref().expect("the dialog");
        assert_eq!((dialog.id, dialog.pick.as_ref()), (2, None));
    });
    let answers = answers.borrow();
    assert!(matches!(answers[0], Err(Error::NotOpen { id: 3 })));
    assert!(answers[1].is_ok());
    assert!(
        matches!(answers[2], Err(Error::DialogOpen)),
        "one at a time"
    );
}

#[gpui::test]
fn a_tree_on_an_ssh_host_offers_no_profile(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    let mut root = task(1, None, TaskState::Running);
    root.host = Some("box".into());
    // Not launched yet, so its own row names no host.
    let waiting = task(2, Some(1), TaskState::AwaitingApproval);
    show(&view, cx, vec![root, waiting], &[], rows());
    assert!(shown(cx, "task-approve-2".into()));
    assert!(!shown(cx, "task-approve-as-2".into()));
}
