//! Reading a session's usage and splitting it: the transcript shapes, the
//! bounds, the estimate's arithmetic, and when no split is shown.
use super::*;
use crate::claude_session::{
    context::{
        self, Breakdown, Estimated, HEAD, Head, Tail, Turn, Unusable, Usage, breakdown, parse_head,
        parse_tail,
    },
    window_size::{AUTOCOMPACT_BUFFER, Window},
};

fn turn(model: &str, context: u64) -> Turn {
    Turn {
        model: model.to_owned(),
        usage: Usage {
            cache_read: context,
            ..Usage::default()
        },
    }
}

fn fresh(first: u64, last: u64) -> (Head, Tail) {
    (
        Head {
            first: Some(turn("claude-opus-5-5", first)),
            ..Head::default()
        },
        Tail {
            last: Some(turn("claude-opus-5-5", last)),
            ..Tail::default()
        },
    )
}

#[test]
fn a_fresh_transcripts_first_reply_is_its_baseline() {
    let head = parse_head(&fixture("fresh.jsonl"));
    assert!(!head.resumed && !head.compacted, "{head:?}");
    let first = head.first.unwrap();
    assert_eq!(first.model, "claude-opus-5-5");
    assert_eq!(
        first.usage,
        Usage {
            cache_creation: 46_043,
            cache_read: 30_189,
            input: 2,
            output: 182,
        }
    );
    assert_eq!(first.usage.context(), 76_234);
}

#[test]
fn a_compact_boundary_marks_the_transcript_compacted() {
    let bytes = fixture("compacted.jsonl");
    assert!(parse_head(&bytes).compacted);
    let tail = parse_tail(&bytes);
    assert!(tail.compacted);
    assert_eq!(tail.last.unwrap().usage.context(), 26_124);
    // Older versions marked it on the summary's user line instead.
    let older = lines(&[
        json!({ "type": "user", "isCompactSummary": true, "message": { "content": "..." } }),
        reply("claude-opus-5-5", 5_000),
    ]);
    assert!(parse_head(&older).compacted);
}

#[test]
fn a_transcript_starting_mid_conversation_is_resumed() {
    assert!(parse_head(&fixture("resumed.jsonl")).resumed);
    // Without a summary line, a first message whose parent is not in the
    // file still is.
    let orphan = lines(&[
        json!({ "type": "user", "uuid": "u2", "parentUuid": "u1", "message": { "content": "go" } }),
        reply("claude-opus-5-5", 5_000),
    ]);
    assert!(parse_head(&orphan).resumed);
    // A parent named by an earlier metadata or attachment line is not.
    let linked = lines(&[
        json!({ "type": "attachment", "uuid": "a1", "parentUuid": null }),
        json!({ "type": "user", "uuid": "u2", "parentUuid": "a1", "message": { "content": "go" } }),
        reply("claude-opus-5-5", 5_000),
    ]);
    assert!(!parse_head(&linked).resumed);
}

#[test]
fn side_chains_api_errors_and_odd_lines_are_not_the_sessions_replies() {
    let bytes = lines(&[
        prompt("go"),
        reply("claude-opus-5-5", 50_000),
        json!({ "type": "assistant", "isSidechain": true,
            "message": { "model": "claude-haiku-5-5", "usage": { "input_tokens": 9 } } }),
        json!({ "type": "assistant", "isApiErrorMessage": true,
            "message": { "model": "claude-opus-5-5", "usage": { "input_tokens": 9 } } }),
        json!({ "type": "assistant", "message": { "model": "<synthetic>", "usage": { "input_tokens": 9 } } }),
        json!({ "type": "assistant", "message": { "model": "claude-opus-5-5" } }),
        json!("not an object"),
    ]);
    let mut bytes = bytes;
    bytes.extend_from_slice(b"{ not json\n");
    let tail = parse_tail(&bytes);
    assert_eq!(tail.last.unwrap().usage.context(), 50_000);
    let head = parse_head(&bytes);
    assert_eq!(head.first.unwrap().usage.context(), 50_000);
}

#[test]
fn a_transcript_without_a_reply_has_no_turn() {
    let bytes = lines(&[prompt("go")]);
    assert_eq!(parse_head(&bytes).first, None);
    assert_eq!(parse_tail(&bytes).last, None);
    let (head, tail) = (parse_head(&bytes), parse_tail(&bytes));
    assert_eq!(context::context(&head, &tail, 0, 0, None), None);
}

#[test]
fn a_first_reply_past_the_head_bound_is_not_found() {
    let home = Home::new();
    let pad = "x".repeat(usize::try_from(HEAD).unwrap());
    let mut bytes = lines(&[json!({ "type": "attachment", "pad": pad })]);
    bytes.extend_from_slice(&lines(&[prompt("go"), reply("claude-opus-5-5", 9_000)]));
    let path = home.transcript(&bytes);
    let located = crate::claude_session::locate::find(&home.roots(), &Session::Path(path)).unwrap();
    let head = context::read_head(&located).unwrap();
    assert_eq!(head.first, None);
    // The tail still finds the last reply past the oversized line.
    let tail = context::read_tail(&located).unwrap();
    assert_eq!(tail.last.as_ref().unwrap().usage.context(), 9_000);
    assert_eq!(
        breakdown(&head, &tail, 0, 0),
        Breakdown::Whole(Unusable::NoFirstTurn)
    );
}

/// The plan's example: 136.5k used of 1M, with a 69k baseline.
#[test]
fn the_split_matches_the_worked_example() {
    let (head, tail) = fresh(69_000, 136_500);
    let context = context::context(&head, &tail, 8_000, 4_700, None).unwrap();
    assert_eq!(context.used, 136_500);
    assert_eq!(
        context.window,
        Some(Window {
            inferred: false,
            tokens: 1_000_000
        })
    );
    assert_eq!(
        context.breakdown,
        Breakdown::Split {
            memory: Estimated(8_000),
            messages: Estimated(67_500),
            skills: Estimated(4_700),
            system_and_tools: Estimated(56_300),
        }
    );
    assert_eq!(context.buffer, Some(Estimated(AUTOCOMPACT_BUFFER)));
    assert_eq!(context.free, Some(Estimated(830_500)));
}

#[test]
fn the_rows_never_go_negative_and_always_sum_to_the_total() {
    for (first, last, memory, skills) in [
        (69_000, 136_500, 8_000, 4_700),
        (10_000, 10_000, 50_000, 50_000),
        (10_000, 20_000, 6_000, 9_000),
        (0, 0, 0, 0),
        (1, u64::MAX / 2, u64::MAX, u64::MAX),
    ] {
        let (head, tail) = fresh(first, last);
        let Breakdown::Split {
            memory,
            messages,
            skills,
            system_and_tools,
        } = breakdown(&head, &tail, memory, skills)
        else {
            panic!("no split for {first} {last}");
        };
        assert_eq!(
            memory.0 + messages.0 + skills.0 + system_and_tools.0,
            last,
            "{first} {last}"
        );
    }
}

#[test]
fn an_unusable_baseline_shows_the_session_as_one_row() {
    let (head, tail) = fresh(90_000, 80_000);
    assert_eq!(
        breakdown(&head, &tail, 0, 0),
        Breakdown::Whole(Unusable::AboveTotal)
    );
    let (mut head, tail) = fresh(1_000, 80_000);
    head.first = Some(turn("claude-sonnet-5-5", 1_000));
    assert_eq!(
        breakdown(&head, &tail, 0, 0),
        Breakdown::Whole(Unusable::OtherModel)
    );
    let (mut head, tail) = fresh(1_000, 80_000);
    head.first = None;
    assert_eq!(
        breakdown(&head, &tail, 0, 0),
        Breakdown::Whole(Unusable::NoFirstTurn)
    );
    let (mut head, tail) = fresh(1_000, 80_000);
    head.resumed = true;
    assert_eq!(
        breakdown(&head, &tail, 0, 0),
        Breakdown::Whole(Unusable::Resumed)
    );
    let (head, mut tail) = fresh(1_000, 80_000);
    tail.compacted = true;
    assert_eq!(
        breakdown(&head, &tail, 0, 0),
        Breakdown::Whole(Unusable::Compacted)
    );
    // The whole row still has the total and the window.
    let context = context::context(&head, &tail, 0, 0, None).unwrap();
    assert_eq!(context.used, 80_000);
    assert!(context.window.is_some());
}

#[test]
fn the_fixtures_resumed_and_compacted_give_no_split() {
    for (name, why) in [
        ("resumed.jsonl", Unusable::Resumed),
        ("compacted.jsonl", Unusable::Compacted),
    ] {
        let bytes = fixture(name);
        assert_eq!(
            breakdown(&parse_head(&bytes), &parse_tail(&bytes), 0, 0),
            Breakdown::Whole(why),
            "{name}"
        );
    }
}

#[test]
fn a_session_keeps_the_largest_window_it_has_shown() {
    // Haiku 4.5's table window is 200K; 300K used means a 1M tier.
    let big = Tail {
        last: Some(turn("claude-haiku-4-5", 300_000)),
        ..Tail::default()
    };
    let first = context::context(&Head::default(), &big, 0, 0, None).unwrap();
    let inferred = Window {
        inferred: true,
        tokens: 1_000_000,
    };
    assert_eq!(first.window, Some(inferred));
    let small = Tail {
        compacted: true,
        last: Some(turn("claude-haiku-4-5", 30_000)),
    };
    let seen = first.window.map(|window| (first.model.as_str(), window));
    let after = context::context(&Head::default(), &small, 0, 0, seen).unwrap();
    assert_eq!(after.window, Some(inferred));
    assert_eq!(
        after.free,
        Some(Estimated(1_000_000 - 30_000 - AUTOCOMPACT_BUFFER))
    );
}

#[test]
fn an_unknown_model_has_no_window_free_space_or_buffer() {
    let tail = Tail {
        last: Some(turn("someone-elses-model", 5_000)),
        ..Tail::default()
    };
    let context = context::context(&Head::default(), &tail, 0, 0, None).unwrap();
    assert_eq!(
        (context.window, context.free, context.buffer),
        (None, None, None)
    );
    assert_eq!(context.used, 5_000);
}

#[test]
fn switching_from_opus_to_haiku_drops_the_opus_window() {
    let opus = Tail {
        last: Some(turn("claude-opus-5-5", 400_000)),
        ..Tail::default()
    };
    let before = context::context(&Head::default(), &opus, 0, 0, None).unwrap();
    let seen = before.window.map(|window| (before.model.as_str(), window));
    let haiku = Tail {
        last: Some(turn("claude-haiku-4-5", 30_000)),
        ..Tail::default()
    };
    let after = context::context(&Head::default(), &haiku, 0, 0, seen).unwrap();
    assert_eq!(
        after.window,
        Some(Window {
            inferred: false,
            tokens: 200_000
        })
    );
    assert_eq!(
        after.free,
        Some(Estimated(200_000 - 30_000 - AUTOCOMPACT_BUFFER))
    );
}
