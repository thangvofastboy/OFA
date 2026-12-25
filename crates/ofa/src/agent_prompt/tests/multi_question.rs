//! Claude Code's several questions at once. The screens are reconstructed
//! from Claude Code's AskUserQuestion layout (tab bar, question, numbered
//! choices with details, "Type something." and "Chat about this" rows, and
//! the review screen), not captured from a live session.

use super::*;

/// The first of three questions, none answered yet.
const FIRST: &str = "\
⏺ I need a few decisions before I start.
──────────────────────────────────────────────
←  ☐ Color  ☐ Size  ☐ Shape  ✔ Submit  →

Which color should the button use?

❯ 1. Red
     Warm and loud, 2 shades.
  2. Blue
     Calm, matches the 3 other buttons.
  3. Type something.
──────────────────────────────────────────────
  4. Chat about this

Enter to select · Tab/Arrow keys to navigate · Esc to cancel
";

/// The second question, after the first was answered.
const SECOND: &str = "\
⏺ I need a few decisions before I start.
──────────────────────────────────────────────
←  ☒ Color  ☐ Size  ☐ Shape  ✔ Submit  →

How big should it be?

❯ 1. Small
     24 px tall.
  2. Large
     40 px tall.
  3. Type something.
──────────────────────────────────────────────
  4. Chat about this

Enter to select · Tab/Arrow keys to navigate · Esc to cancel
";

/// The review screen after every question was answered.
const REVIEW: &str = "\
⏺ I need a few decisions before I start.
──────────────────────────────────────────────
←  ☒ Color  ☒ Size  ☒ Shape  ✔ Submit  →

Review your answers

 ● Which color should the button use?
   → Blue
 ● How big should it be?
   → Small
 ● Which shape?
   → Round

Ready to submit your answers?

❯ 1. Submit answers
  2. Cancel
";

fn tabbed(screen: &str) -> Prompt {
    read(screen).expect("a menu")
}

#[test]
fn a_tab_bar_tells_which_question_of_how_many_is_shown() {
    let first = tabbed(FIRST);
    assert_eq!(
        first.step,
        Some(Step {
            index: Some(1),
            total: 3,
            header: Some("Color".to_owned()),
            review: false,
        })
    );
    assert_eq!(
        first.question.last().map(String::as_str),
        Some("Which color should the button use?")
    );
    let labels: Vec<&str> = first.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        ["Red", "Blue", "Type something.", "Chat about this"]
    );
    let second = tabbed(SECOND).step.expect("a step");
    assert_eq!((second.index, second.total), (Some(2), 3));
    assert_eq!(second.header.as_deref(), Some("Size"));
}

#[test]
fn the_review_screen_offers_submit_and_cancel() {
    let review = tabbed(REVIEW);
    let step = review.step.clone().expect("a step");
    assert!(step.review);
    assert_eq!((step.index, step.total), (None, 3));
    let labels: Vec<&str> = review.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Submit answers", "Cancel"]);
}

#[test]
fn a_lone_question_and_a_permission_prompt_have_no_step() {
    assert_eq!(tabbed(QUESTION).step, None);
    assert_eq!(tabbed(PERMISSION).step, None);
    assert_eq!(tabbed(CODEX).step, None);
}

#[test]
fn a_tap_on_the_first_question_takes_exactly_one_choice() {
    let first = tabbed(FIRST);
    let plan = plan(&first, choose(&first, 2, None)).expect("a plan");
    assert_eq!(
        plan,
        Plan::Step {
            moves: vec![ClientKeyCode::Down]
        }
    );
    let sent = messages(plan);
    // The move and the one Enter go apart; no words, no digit, no second Enter.
    assert_eq!(
        sent,
        [
            vec![press(ClientKeyCode::Down)],
            vec![press(ClientKeyCode::Enter)]
        ]
    );
    let enters = sent
        .iter()
        .flatten()
        .filter(|event| **event == press(ClientKeyCode::Enter))
        .count();
    assert_eq!(enters, 1);
    assert!(
        !sent
            .iter()
            .flatten()
            .any(|event| matches!(event, ClientPaneInputEvent::TextCommit(_)))
    );
}

#[test]
fn the_highlighted_choice_is_taken_with_enter_alone() {
    let first = tabbed(FIRST);
    let sent = messages(plan(&first, choose(&first, 1, None)).expect("a plan"));
    assert_eq!(sent, [vec![press(ClientKeyCode::Enter)]]);
}

#[test]
fn an_answer_to_the_first_question_never_lands_on_the_second() {
    let first = tabbed(FIRST);
    let late = choose(&first, 1, None);
    // Same number and label offered on the next question: still refused,
    // as the tab bar and the question changed.
    let mut second = tabbed(SECOND);
    second.choices[0].label = "Red".to_owned();
    assert_eq!(plan(&second, late.clone()), Err(Error::Changed));
    // Even when the next question shares the first one's line and choices,
    // its tab bar's tick alone refuses the late answer.
    let alike = tabbed(&FIRST.replace("☐ Color", "☒ Color"));
    assert_eq!(alike.choices, first.choices);
    assert_eq!(alike.question.last(), first.question.last());
    assert_eq!(plan(&alike, late), Err(Error::Changed));
}

#[test]
fn a_highlight_only_redraw_keeps_the_question_the_same() {
    // Only the highlight moved: the same question, which the remote fence
    // refuses for a while after an answer (see `remote/tests/answered.rs`).
    let first = tabbed(FIRST);
    let moved = tabbed(
        &FIRST
            .replace("❯ 1. Red", "  1. Red")
            .replace("  2. Blue", "❯ 2. Blue"),
    );
    assert_eq!(moved.selected, 1);
    assert_eq!(moved.question, first.question);
}

#[test]
fn a_countdown_above_the_menu_is_not_read_nor_part_of_the_question() {
    let first = tabbed(FIRST);
    // Quoted in the agent's output above the menu: not Claude Code's own.
    let quoted = tabbed(&FIRST.replace(
        "⏺ I need a few decisions before I start.",
        "⏺ It said auto-continue in 30s earlier.",
    ));
    assert_eq!(quoted.auto_continue_secs, None);
    // Drawn just above the choices: its seconds never enter the question,
    // so the question stays the same as it counts down.
    let above = |secs: u32| {
        tabbed(&FIRST.replace(
            "Which color should the button use?\n",
            &format!(
                "Which color should the button use?\nauto-continue in {secs}s · any key to stay\n"
            ),
        ))
    };
    assert_eq!(above(9).question, first.question);
    assert_eq!(above(8).question, above(9).question);
}

#[test]
fn a_countdown_below_the_menu_keeps_the_question_the_same() {
    let counting = |secs: u32| {
        tabbed(&FIRST.replace(
            "Enter to select",
            &format!("auto-continue in {secs}s · any key to stay\nEnter to select"),
        ))
    };
    assert_eq!(counting(12).question, tabbed(FIRST).question);
    // An answer read at 12 s is still the question shown at 11 s.
    let shown = counting(12);
    let late = choose(&shown, 2, None);
    assert!(plan(&counting(11), late).is_ok());
}

#[test]
fn a_countdown_line_is_read_and_never_answered() {
    let counting = FIRST.replace(
        "Enter to select",
        "auto-continue in 12s · any key to stay\nEnter to select",
    );
    let prompt = tabbed(&counting);
    assert_eq!(prompt.auto_continue_secs, Some(12));
    let json = serde_json::to_value(&prompt).expect("json");
    assert_eq!(json["auto_continue_secs"], 12);
    assert_eq!(tabbed(FIRST).auto_continue_secs, None);
    assert!(
        serde_json::to_value(tabbed(FIRST))
            .expect("json")
            .get("auto_continue_secs")
            .is_none()
    );
    // Answering sends only the choice: no key to stay.
    let sent = messages(plan(&prompt, choose(&prompt, 1, None)).expect("a plan"));
    assert_eq!(sent, [vec![press(ClientKeyCode::Enter)]]);
    assert_eq!(auto_continue("auto-continue in 0s"), None);
    assert_eq!(auto_continue("auto-continue in soon"), None);
}

#[test]
fn words_on_a_tabbed_question_go_only_into_its_text_row() {
    let first = tabbed(FIRST);
    let typed = plan(&first, choose(&first, 3, Some("teal"))).expect("a plan");
    assert_eq!(
        typed,
        Plan::StepWords {
            moves: vec![ClientKeyCode::Down, ClientKeyCode::Down],
            text: "teal".to_owned(),
        }
    );
    assert_eq!(
        messages(typed),
        [
            vec![press(ClientKeyCode::Down), press(ClientKeyCode::Down)],
            vec![ClientPaneInputEvent::TextCommit("teal".to_owned())],
            vec![press(ClientKeyCode::Enter)],
        ]
    );
    // A choice that takes no words never types its label.
    let picked = plan(&first, choose(&first, 2, Some("Blue"))).expect("a plan");
    assert!(matches!(picked, Plan::Step { .. }));
}

#[test]
fn the_review_screen_submits_with_one_enter() {
    let review = tabbed(REVIEW);
    let sent = messages(plan(&review, choose(&review, 1, None)).expect("a plan"));
    assert_eq!(sent, [vec![press(ClientKeyCode::Enter)]]);
}

#[test]
fn a_step_serializes_only_when_there_is_one() {
    let json = serde_json::to_value(tabbed(FIRST)).expect("json");
    assert_eq!(json["step"]["index"], 1);
    assert_eq!(json["step"]["total"], 3);
    assert_eq!(json["step"]["header"], "Color");
    assert!(json["step"].get("review").is_none());
    let review = serde_json::to_value(tabbed(REVIEW)).expect("json");
    assert_eq!(review["step"]["review"], true);
    assert!(review["step"].get("index").is_none());
    let lone = serde_json::to_value(tabbed(QUESTION)).expect("json");
    assert!(lone.get("step").is_none());
    // An older phone's copy without a step still reads.
    let old: Prompt = serde_json::from_value(serde_json::json!({
        "question": ["Q?"], "choices": [{"number": 1, "label": "A"}], "selected": 0
    }))
    .expect("an old prompt");
    assert_eq!(old.step, None);
}
