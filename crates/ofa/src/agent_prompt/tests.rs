// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-client/src/herdr/prompt/tests.rs
// and crates/sheprd-remote-control/src/web/tests/prompt.rs. Changes: Herdr key codes; marker-less
// lists, two markers, wrapped details, bounds and one-line words added.
#![allow(clippy::expect_used)]

use super::*;

/// Claude Code's question, as the pane shows it.
const QUESTION: &str = "\
⏺ Ran 1 shell command
──────────────────────────────────────────────
 ☐ Capture

│ Should a tap answer at once, or ask to confirm first?

❯ 1. Answer immediately
     Like tapping a reply button in Messages.
  2. Confirm first
     Show the choice, then a Send button.
  3. Type something.
──────────────────────────────────────────────
  4. Chat about this

Enter to select · ↑/↓ to navigate · Esc to cancel
";

/// Claude Code's permission prompt, framed.
const PERMISSION: &str = "\
╭──────────────────────────────────────────╮
│ Bash command                             │
│                                          │
│   rm -rf build                           │
│   Remove the build folder                │
│                                          │
│ Do you want to proceed?                  │
│   1. Yes                                 │
│ ❯ 2. Yes, and don't ask again for rm     │
│   3. No, and tell Claude what to do (esc)│
╰──────────────────────────────────────────╯
";

/// Codex's approval.
const CODEX: &str = "\
  Would you like to run the following command?

  $ cargo test

› 1. Yes, proceed (y)
  2. Yes, and don't ask again for this command (a)
  3. No, and tell Codex what to do differently (esc)
";

fn approval(command: &str) -> Prompt {
    read(&format!(
        "Bash command\n  {command}\nDo you want to proceed?\n❯ 1. Yes\n  2. No\n  3. Type something.\n"
    ))
    .expect("a menu")
}

fn choose(shown: &Prompt, number: u32, text: Option<&str>) -> Choose {
    let label = shown
        .choices
        .iter()
        .find(|choice| choice.number == number)
        .expect("a shown choice")
        .label
        .clone();
    Choose {
        question: shown.question.clone(),
        number,
        label,
        text: text.map(str::to_owned),
    }
}

#[test]
fn reads_a_question_its_choices_and_their_details() {
    let prompt = read(QUESTION).expect("a menu");
    assert_eq!(
        prompt.question,
        [
            "Capture",
            "Should a tap answer at once, or ask to confirm first?"
        ]
    );
    assert_eq!(prompt.selected, 0);
    let labels: Vec<_> = prompt.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Answer immediately",
            "Confirm first",
            "Type something.",
            "Chat about this"
        ]
    );
    assert_eq!(
        prompt.choices[0].detail.as_deref(),
        Some("Like tapping a reply button in Messages.")
    );
    assert_eq!(prompt.choices[2].detail, None);
    assert!(prompt.choices[2].text);
    assert!(!prompt.choices[0].text);
}

#[test]
fn reads_a_framed_permission_prompt_with_its_command() {
    let prompt = read(PERMISSION).expect("a menu");
    assert_eq!(
        prompt.question,
        [
            "Bash command",
            "rm -rf build",
            "Remove the build folder",
            "Do you want to proceed?"
        ]
    );
    assert_eq!(prompt.selected, 1);
    assert_eq!(prompt.choices.len(), 3);
    assert_eq!(
        prompt.choices[2].label,
        "No, and tell Claude what to do (esc)"
    );
}

#[test]
fn reads_codex_approvals() {
    let prompt = read(CODEX).expect("a menu");
    assert_eq!(prompt.selected, 0);
    assert_eq!(prompt.choices[0].label, "Yes, proceed (y)");
    assert_eq!(
        prompt.question,
        [
            "Would you like to run the following command?",
            "$ cargo test"
        ]
    );
}

#[test]
fn a_numbered_list_in_an_answer_is_not_a_menu() {
    let answer = "Steps:\n1. Build it\n2. Test it\n3. Ship it\n";
    assert_eq!(read(answer), None);
    // Two markers cannot say which choice is highlighted.
    assert_eq!(read("❯ 1. One\n❯ 2. Two\n"), None);
    assert_eq!(read(""), None);
}

#[test]
fn a_long_numbered_answer_without_a_marker_is_not_a_menu() {
    let answer: String = (1..=30)
        .map(|n| format!("{n}. Step {n} of the plan\n   with a note under it\n"))
        .collect();
    assert_eq!(read(&answer), None);
}

#[test]
fn a_marker_on_a_second_choice_of_two_marked_is_refused() {
    let screen = "Pick one\n  1. Left\n❯ 2. Middle\n› 3. Right\n";
    assert_eq!(read(screen), None);
}

#[test]
fn a_detail_wrapped_over_lines_is_one_detail() {
    let screen = "\
Which way?
❯ 1. Rebase
     Replays your commits on top of main,
     one by one.
  2. Merge
";
    let prompt = read(screen).expect("a menu");
    assert_eq!(
        prompt.choices[0].detail.as_deref(),
        Some("Replays your commits on top of main, one by one.")
    );
    assert_eq!(prompt.choices[1].detail, None);
}

#[test]
fn lines_choices_and_the_question_are_bounded() {
    let long = "x".repeat(MAX_LINE * 2);
    let mut screen: String = (0..20).map(|n| format!("context line {n}\n")).collect();
    screen.push_str(&format!("❯ 1. {long}\n"));
    for n in 2..=20 {
        screen.push_str(&format!("  {n}. choice\n"));
    }
    let prompt = read(&screen).expect("a menu");
    assert_eq!(prompt.choices[0].label.chars().count(), MAX_LINE);
    assert!(prompt.choices.len() <= MAX_CHOICES);
    assert!(prompt.question.len() <= MAX_CONTEXT);
}

#[test]
fn the_last_menu_on_screen_wins() {
    let screen = format!("❯ 1. Old\n  2. Older\n{CODEX}");
    assert_eq!(
        read(&screen).expect("a menu").choices[0].label,
        "Yes, proceed (y)"
    );
}

#[test]
fn keys_move_the_highlight_then_take_it() {
    let prompt = read(PERMISSION).expect("a menu");
    assert_eq!(keys_to(&prompt, 1), [ClientKeyCode::Enter]);
    assert_eq!(
        keys_to(&prompt, 2),
        [ClientKeyCode::Down, ClientKeyCode::Enter]
    );
    assert_eq!(
        keys_to(&prompt, 0),
        [ClientKeyCode::Up, ClientKeyCode::Enter]
    );
}

#[test]
fn an_answer_takes_the_choice_it_was_shown() {
    let shown = approval("ls");
    assert_eq!(
        plan(&shown, choose(&shown, 2, None)),
        Ok(Plan::Keys(vec![ClientKeyCode::Down, ClientKeyCode::Enter]))
    );
}

#[test]
fn a_late_answer_never_approves_another_command() {
    let shown = approval("ls");
    let now = approval("rm -rf build");
    // The same "Yes" under the same number, for a command never shown.
    assert_eq!(plan(&now, choose(&shown, 1, None)), Err(Error::Changed));
    // A label that differs under the same number is refused too.
    let mut swapped = choose(&shown, 1, None);
    swapped.label = "No".to_owned();
    assert_eq!(plan(&shown, swapped), Err(Error::Changed));
}

#[test]
fn words_go_into_the_choice_that_takes_them() {
    let shown = approval("ls");
    assert_eq!(
        plan(&shown, choose(&shown, 3, Some("use git clean"))),
        Ok(Plan::Words {
            moves: vec![ClientKeyCode::Down, ClientKeyCode::Down],
            text: "use git clean".into(),
        })
    );
    assert_eq!(
        plan(&shown, choose(&shown, 3, Some("  "))),
        Err(Error::NeedsWords)
    );
    assert_eq!(
        plan(&shown, choose(&shown, 3, None)),
        Err(Error::NeedsWords)
    );
    // A newline would answer before the words end.
    assert_eq!(
        plan(&shown, choose(&shown, 3, Some("one\nrm -rf /"))),
        Err(Error::NeedsWords)
    );
    let long = "x".repeat(MAX_TEXT + 1);
    assert_eq!(
        plan(&shown, choose(&shown, 3, Some(&long))),
        Err(Error::NeedsWords)
    );
}

#[test]
fn a_typed_answer_sends_its_enter_apart() {
    let typed = messages(Plan::Words {
        moves: vec![ClientKeyCode::Down],
        text: "why".into(),
    });
    assert_eq!(typed.len(), 2);
    assert_eq!(
        typed[0].last(),
        Some(&ClientPaneInputEvent::TextCommit("why".into()))
    );
    assert_eq!(typed[1], [press(ClientKeyCode::Enter)]);
    let keys = messages(Plan::Keys(vec![ClientKeyCode::Up, ClientKeyCode::Enter]));
    assert_eq!(
        keys,
        [vec![press(ClientKeyCode::Up), press(ClientKeyCode::Enter)]]
    );
}

#[test]
fn the_prompt_serializes_as_the_phone_reads_it() {
    let prompt = read(PERMISSION).expect("a menu");
    let json = serde_json::to_value(&prompt).expect("json");
    assert_eq!(json["selected"], 1);
    assert_eq!(json["choices"][0]["number"], 1);
    assert_eq!(json["choices"][0]["label"], "Yes");
    // An absent detail and a choice without words leave their fields out.
    assert!(json["choices"][0].get("detail").is_none());
    assert!(json["choices"][0].get("text").is_none());
}

mod multi_question;
