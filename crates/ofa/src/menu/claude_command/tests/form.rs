//! A row with slots fills its form first: values the catalog refuses stay
//! in the form, a Custom row always asks, and only then is anything typed.
use super::*;
use crate::menu::claude_command::form::Field;

fn custom(group: claude_commands::Group) -> &'static Row {
    claude_commands::all()
        .find(|row| row.group == group && row.is_custom())
        .unwrap()
}

fn open(view: &gpui::Entity<HerdrWindow>, row: &'static Row, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_claude_form(row, Some(PANE.to_owned()), window, cx)
        })
    });
    view.update(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::ClaudeForm))
    });
}

/// Types `text` into the form's `index`th slot.
fn fill(view: &gpui::Entity<HerdrWindow>, index: usize, text: &str, cx: &mut VisualTestContext) {
    let input = view.update(cx, |view, _| {
        match &view.menu.claude_form.as_ref().unwrap().fields[index] {
            Field::Text(input) => input.clone(),
            Field::Choice(_) => panic!("slot {index} is a choice"),
        }
    });
    input.update(cx, |input, cx| input.set_text_selected(text, cx));
}

fn submit(view: &gpui::Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    settle(view, cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.submit_claude_form(window, cx)));
}

fn form_error(view: &gpui::Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<String> {
    view.update(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::ClaudeForm));
        view.menu.claude_form.as_ref().unwrap().error.clone()
    })
}

#[gpui::test]
fn a_number_outside_its_range_stays_in_the_form(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    open(&view, row("profile.auto_threshold"), cx);
    for refused in ["", "0", "101", "5 --force", "abc"] {
        fill(&view, 0, refused, cx);
        submit(&view, cx);
        assert!(form_error(&view, cx).is_some(), "{refused:?}");
    }
    nothing_typed(&mut peer);
    fill(&view, 0, "80", cx);
    submit(&view, cx);
    view.update(cx, |view, _| assert_eq!(view.menu.page, None));
    assert_eq!(next_input(&mut peer), words("/profile auto threshold 80"));
}

#[gpui::test]
fn a_choice_is_typed_only_once_one_is_picked(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    open(&view, row("profile.auto_toggle"), cx);
    submit(&view, cx);
    assert!(form_error(&view, cx).is_some());
    nothing_typed(&mut peer);
    view.update(cx, |view, cx| view.choose_claude_slot(0, "off", cx));
    submit(&view, cx);
    assert_eq!(next_input(&mut peer), words("/profile auto off"));
}

#[gpui::test]
fn a_word_that_is_a_subcommand_or_a_flag_is_refused(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    open(&view, row("profile.new"), cx);
    for refused in ["delete", "-x", "--force", "a b", "a\"b"] {
        fill(&view, 0, refused, cx);
        submit(&view, cx);
        assert!(form_error(&view, cx).is_some(), "{refused:?}");
    }
    nothing_typed(&mut peer);
}

#[gpui::test]
fn a_custom_command_always_asks_first(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    // Even text that would type at once from its own row.
    open(&view, custom(claude_commands::Group::Profile), cx);
    fill(&view, 0, "list", cx);
    submit(&view, cx);
    view.update(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::ClaudeCommand));
        let question = view.menu.claude_command.as_ref().unwrap();
        assert_eq!(question.prepared.rendered.text, "/profile list");
        assert_eq!(question.prepared.rendered.danger, Danger::Destructive);
    });
    nothing_typed(&mut peer);
    cx.update(|window, cx| view.update(cx, |view, cx| view.confirm_claude_command(window, cx)));
    assert_eq!(next_input(&mut peer), words("/profile list"));
}

#[gpui::test]
fn a_custom_command_that_carries_a_secret_is_refused(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    open(&view, custom(claude_commands::Group::Profile), cx);
    for refused in [
        "api-key work sk-123",
        "add-token x",
        "list\u{feff}api-key",
        "a;b",
    ] {
        fill(&view, 0, refused, cx);
        submit(&view, cx);
        assert!(form_error(&view, cx).is_some(), "{refused:?}");
    }
    nothing_typed(&mut peer);
}

#[gpui::test]
fn a_held_enter_does_not_submit_the_form(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    open(&view, row("profile.auto_threshold"), cx);
    fill(&view, 0, "80", cx);
    settle(&view, cx);
    cx.update(|window, cx| {
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: crate::host_keys::parse("enter").unwrap(),
                is_held: true,
                prefer_character_input: false,
            }),
            cx,
        );
    });
    view.update(cx, |view, _| {
        assert_eq!(view.menu.page, Some(Page::ClaudeForm))
    });
    nothing_typed(&mut peer);
}

#[gpui::test]
fn a_host_switch_while_the_form_is_open_types_nothing(cx: &mut TestAppContext) {
    let (view, cx, mut peer) = window(cx, AgentStatus::Idle);
    open(&view, row("profile.auto_threshold"), cx);
    fill(&view, 0, "80", cx);
    // Another host is selected; its `w1:p1` may be another agent.
    view.update(cx, |view, _| {
        let target = view.endpoints[0].connection.target.clone();
        view.endpoints.push(crate::endpoint::Endpoint::new(
            "other".to_owned(),
            "Other".to_owned(),
            target,
            true,
        ));
        view.selected_endpoint = 1;
    });
    submit(&view, cx);
    let error = form_error(&view, cx);
    assert_eq!(
        error.as_deref(),
        Some("The selected host changed since this was opened; open it again")
    );
    view.update(cx, |view, _| view.selected_endpoint = 0);
    nothing_typed(&mut peer);
}
