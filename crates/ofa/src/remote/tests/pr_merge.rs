//! `POST /api/pr/merge`: off unless `allow_merge`, a checked body, the head
//! pin, mergeability and methods, one merge at a time, and statuses that
//! keep each refusal's meaning. The window's side is `pr::check_merge`.
use super::pr_log::{Phone, phone};
use crate::pull_request::{MergeMethod, MergeState, PullRequest, ReviewDecision, fixture};
use crate::remote::{api::Failure, config::Settings, http::Method, pr};
use serde_json::{Value, json};
use std::sync::mpsc;

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn allowed() -> Phone {
    phone(Settings {
        allow_merge: true,
        ..Settings::default()
    })
}

fn merge(phone: &Phone, head: &str, method: &str) -> (u16, Value) {
    let body = json!({ "head": head, "method": method }).to_string();
    phone.call(Method::Post, "/api/pr/merge", Some(&body))
}

/// The fixture as GitHub reports a pull request ready to merge.
fn ready() -> PullRequest {
    let mut pr = fixture().unwrap();
    pr.merge_state_status = MergeState::Clean;
    pr.review_decision = ReviewDecision::Approved;
    pr.merge_methods = vec![MergeMethod::Squash];
    pr
}

#[test]
fn merging_is_off_unless_the_file_turns_it_on() {
    let phone = phone(Settings::default());
    let (status, body) = merge(&phone, HEAD, "squash");
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("merge_disabled"))
    );
    assert!(phone.calls().is_empty());
    let (_, pr) = phone.call(Method::Get, "/api/pr", None);
    assert_eq!(pr["allow_merge"], false);
    assert_eq!(
        allowed().call(Method::Get, "/api/pr", None).1["allow_merge"],
        true
    );
}

#[test]
fn a_merge_names_a_full_head_and_a_known_method() {
    let phone = allowed();
    for body in [
        json!({ "method": "squash" }),
        json!({ "head": HEAD }),
        json!({ "head": "0123456", "method": "squash" }),
        json!({ "head": format!("{}g", &HEAD[1..]), "method": "squash" }),
        json!({ "head": HEAD, "method": "SQUASH" }),
        json!({ "head": HEAD, "method": "fast-forward" }),
        json!([HEAD]),
    ] {
        let (status, answer) = phone.call(Method::Post, "/api/pr/merge", Some(&body.to_string()));
        assert_eq!(
            (status, answer["error"].as_str()),
            (400, Some("bad_request")),
            "{body}"
        );
    }
    assert!(phone.calls().is_empty());
    assert_eq!(phone.call(Method::Get, "/api/pr/merge", None).0, 405);
}

#[test]
fn a_merge_reaches_the_app_with_the_phones_name() {
    let phone = allowed();
    let merged = json!({ "merged": true, "number": 8, "message": "Merged pull request #8" });
    phone.answer(Ok(merged.clone()));
    assert_eq!(merge(&phone, HEAD, "rebase"), (200, merged));
    assert_eq!(phone.calls(), [format!("merge {HEAD} Rebase Phone")]);
}

#[test]
fn refusals_keep_their_meaning() {
    let phone = allowed();
    let cases = [
        (pr::Error::HeadMoved, 409, "head_moved"),
        (pr::Error::NotFollowed, 409, "not_followed"),
        (pr::Error::MethodNotAllowed, 422, "method_not_allowed"),
        (
            pr::Error::NotMergeable { reason: "draft" },
            422,
            "not_mergeable",
        ),
        (pr::Error::NoPullRequest, 404, "not_found"),
        (
            pr::Error::Denied(Box::new(crate::Error::PrActionTarget)),
            403,
            "policy",
        ),
        (
            pr::Error::GitHub(Box::new(crate::Error::GitHubRejected("moved".into()))),
            502,
            "github",
        ),
        (pr::Error::App(Failure::Unavailable), 504, "unavailable"),
    ];
    for (failure, status, code) in cases {
        phone.answer(Err(failure));
        let (got, body) = merge(&phone, HEAD, "squash");
        assert_eq!((got, body["error"].as_str()), (status, Some(code)));
    }
    phone.answer(Err(pr::Error::NotMergeable {
        reason: "conflicts",
    }));
    assert_eq!(merge(&phone, HEAD, "squash").1["reason"], "conflicts");
}

#[test]
fn a_second_merge_is_refused_while_one_runs() {
    let phone = allowed();
    let (started, wait_start) = mpsc::channel();
    let (release, wait_release) = mpsc::channel();
    *phone.prs.hold.lock().unwrap() = Some((started, wait_release));
    let api = phone.api.clone();
    let token = phone.token.clone();
    let body = json!({ "head": HEAD, "method": "squash" }).to_string();
    let first = std::thread::spawn(move || {
        let request =
            super::pr_log::request(Method::Post, "/api/pr/merge", Some(&token), Some(&body));
        api.handle(&request, std::time::Instant::now(), 1).status
    });
    wait_start.recv().unwrap();
    let (status, body) = merge(&phone, HEAD, "squash");
    assert_eq!(
        (status, body["error"].as_str()),
        (409, Some("merge_running"))
    );
    release.send(()).unwrap();
    assert_eq!(first.join().unwrap(), 200);
    // Once it answered, the next merge is heard again.
    assert_eq!(merge(&phone, HEAD, "squash").0, 200);
    assert_eq!(phone.calls().len(), 2);
}

#[test]
fn the_window_merges_only_the_head_it_showed_when_github_allows_it() {
    let pr = ready();
    assert!(pr::check_merge(&pr, HEAD, MergeMethod::Squash).is_ok());
    assert!(matches!(
        pr::check_merge(&pr, &HEAD.replace('0', "f"), MergeMethod::Squash),
        Err(pr::Error::HeadMoved)
    ));
    assert!(matches!(
        pr::check_merge(&pr, HEAD, MergeMethod::Merge),
        Err(pr::Error::MethodNotAllowed)
    ));
    let mut unknown_head = ready();
    unknown_head.head_ref_oid.clear();
    assert!(matches!(
        pr::check_merge(&unknown_head, "", MergeMethod::Squash),
        Err(pr::Error::HeadMoved)
    ));
}

#[test]
fn the_reason_a_pull_request_cannot_be_merged_is_a_code() {
    let blocked = fixture().unwrap();
    assert_eq!(pr::merge_block(&blocked), Some("review_required"));
    assert!(matches!(
        pr::check_merge(&blocked, HEAD, MergeMethod::Squash),
        Err(pr::Error::NotMergeable {
            reason: "review_required"
        })
    ));
    let mut pr = ready();
    for (state, reason) in [
        (MergeState::Dirty, Some("conflicts")),
        (MergeState::Behind, Some("behind")),
        (MergeState::Unknown, Some("checking")),
        (MergeState::Blocked, Some("blocked")),
        (MergeState::Unstable, None),
        (MergeState::HasHooks, None),
    ] {
        pr.merge_state_status = state;
        assert_eq!(pr::merge_block(&pr), reason, "{state:?}");
    }
    pr.merge_state_status = MergeState::Clean;
    pr.is_draft = true;
    assert_eq!(pr::merge_block(&pr), Some("draft"));
}

#[test]
fn the_phone_reads_the_head_methods_and_readiness() {
    let body = pr::body(&ready());
    assert_eq!(body["head_oid"], HEAD);
    assert_eq!(body["head"], "feature");
    assert_eq!(body["merge_methods"], json!(["squash"]));
    assert_eq!(body["mergeable"], true);
    assert_eq!(body["merge_block"], Value::Null);
    let blocked = pr::body(&fixture().unwrap());
    assert_eq!(blocked["mergeable"], false);
    assert_eq!(blocked["merge_block"], "review_required");
    assert_eq!(
        blocked["merge_methods"],
        json!(["merge", "squash", "rebase"])
    );
}
