//! Editing, commenting on, and archiving a Linear issue: each opens a dialog
//! or a confirmation first, and nothing is sent until the user confirms.
use super::linear::{click, open};
use super::*;
use crate::orchestrator::{LinearAsk, LinearReply, service::LinearAnswer, view::dispatch::Confirm};
use gpui::TestAppContext;
use std::sync::Arc;

#[gpui::test]
fn archive_asks_before_anything_is_sent(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, None, cx);
    click(cx, "orchestrator-linear-archive");
    let confirm = cx.update(|_, cx| view.read(cx).confirm.clone());
    assert!(
        matches!(
            confirm,
            Some(Confirm::LinearArchive { ref identifier, .. }) if identifier == "ENG-12"
        ),
        "{confirm:?}"
    );
    assert!(cx.update(|_, cx| view.read(cx).notice.is_none()));
}

#[gpui::test]
fn edit_and_comment_open_a_dialog_that_cancel_closes(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, None, cx);
    for button in ["orchestrator-linear-edit", "orchestrator-linear-comment"] {
        click(cx, button);
        assert!(
            cx.update(|_, cx| view.read(cx).linear_create.is_some()),
            "{button}"
        );
        assert!(
            cx.debug_bounds("orchestrator-linear-create-submit")
                .is_some()
        );
        click(cx, "orchestrator-linear-create-cancel");
        assert!(
            cx.update(|_, cx| view.read(cx).linear_create.is_none()),
            "{button}"
        );
    }
}

#[gpui::test]
fn an_empty_comment_keeps_the_dialog_open_instead_of_sending(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, None, cx);
    click(cx, "orchestrator-linear-comment");
    click(cx, "orchestrator-linear-create-submit");
    assert!(cx.update(|_, cx| view.read(cx).linear_create.is_some()));
}

#[gpui::test]
fn other_providers_have_no_edit_comment_or_archive_buttons(cx: &mut TestAppContext) {
    let (_view, cx) = open(Provider::Github, None, cx);
    for button in [
        "orchestrator-linear-edit",
        "orchestrator-linear-comment",
        "orchestrator-linear-archive",
    ] {
        assert!(cx.debug_bounds(button).is_none(), "{button}");
    }
}

#[gpui::test]
fn analyze_and_draft_comment_ask_for_agreement_before_sending_text(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, None, cx);
    for (button, expected) in [
        ("orchestrator-linear-analyze", LinearAsk::Analyze),
        ("orchestrator-linear-draft-comment", LinearAsk::DraftComment),
    ] {
        click(cx, button);
        let confirm = cx.update(|_, cx| view.read(cx).confirm.clone());
        assert!(
            matches!(confirm, Some(Confirm::LinearAi { ask, .. }) if ask == expected),
            "{button}: {confirm:?}"
        );
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.close_overlays(window, cx);
            })
        });
    }
}

#[gpui::test]
fn a_comment_draft_opens_the_comment_dialog_and_is_never_posted_by_itself(cx: &mut TestAppContext) {
    let (view, cx) = open(Provider::Linear, None, cx);
    let key = cx.update(|_, cx| view.read(cx).snapshot.items[0].key.canonical());
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.snapshot.linear_ai = Some(LinearAnswer {
                seq: 1,
                item: key,
                result: Arc::new(Ok(LinearReply::CommentDraft("Looking at it today.".into()))),
            });
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view.read(cx).linear_create.is_none()));
    click(cx, "orchestrator-linear-draft-use");
    assert!(cx.update(|_, cx| view.read(cx).linear_create.is_some()));
    assert!(cx.update(|_, cx| view.read(cx).notice.is_none()));
}
