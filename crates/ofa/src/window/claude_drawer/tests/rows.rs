use super::*;
use crate::window::claude_drawer::rows::{context_rows, tokens, used_line};

#[test]
fn token_counts_read_short() {
    for (count, text) in [
        (0, "0"),
        (999, "999"),
        (1_000, "1k"),
        (4_700, "4.7k"),
        (56_300, "56.3k"),
        (136_500, "136.5k"),
        (830_500, "830.5k"),
        (999_960, "1M"),
        (1_000_000, "1M"),
        (1_250_000, "1.3M"),
    ] {
        assert_eq!(tokens(count), text, "{count}");
    }
}

#[test]
fn the_plans_worked_example_shows_its_figures() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    drawer.apply(
        resolved(target("p1"), Ok(gathered("/t/a.jsonl", false))),
        &mut kept,
    );
    let context = drawer.context.as_ref().unwrap();
    assert_eq!(used_line(context), "Used 14% · 136.5k / 1M");
    let shown: Vec<(&str, String)> = context_rows(context)
        .iter()
        .map(|row| (row.label, tokens(row.tokens)))
        .collect();
    assert_eq!(
        shown,
        [
            ("Messages", "67.5k".to_owned()),
            ("System prompt + tools", "56.3k".to_owned()),
            ("Memory files", "8k".to_owned()),
            ("Skills", "4.7k".to_owned()),
            ("Autocompact buffer", "33k".to_owned()),
            ("Free space", "830.5k".to_owned()),
        ]
    );
    // Messages and the three baseline rows sum to the total.
    let split: u64 = context_rows(context)[..4]
        .iter()
        .map(|row| row.tokens)
        .sum();
    assert_eq!(split, context.used);
}

#[test]
fn an_unknown_model_shows_the_total_alone() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    let mut session = gathered("/t/a.jsonl", false);
    session.head.first = Some(turn("some-model", 1_000));
    session.tail = tail("some-model", 5_000);
    drawer.apply(resolved(target("p1"), Ok(session)), &mut kept);
    let context = drawer.context.as_ref().unwrap();
    assert_eq!(used_line(context), "Used 5k");
    let labels: Vec<&str> = context_rows(context).iter().map(|row| row.label).collect();
    assert_eq!(
        labels,
        [
            "Messages",
            "System prompt + tools",
            "Memory files",
            "Skills"
        ]
    );
}

#[test]
fn a_window_inferred_from_usage_reads_at_least() {
    let mut kept = Kept::default();
    let mut drawer = drawer_on("p1");
    let mut session = gathered("/t/a.jsonl", false);
    session.head.first = Some(turn("claude-haiku-4-5", 20_000));
    session.tail = tail("claude-haiku-4-5", 250_000);
    drawer.apply(resolved(target("p1"), Ok(session)), &mut kept);
    assert_eq!(
        used_line(drawer.context.as_ref().unwrap()),
        "Used 25% · 250k / ≥1M"
    );
}
