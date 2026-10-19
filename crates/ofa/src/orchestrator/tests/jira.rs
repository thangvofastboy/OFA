use super::*;
use crate::orchestrator::jira;

fn source() -> SourceKey {
    SourceKey {
        provider: Provider::Jira,
        host: "acme.atlassian.net".into(),
        repository: "ENG".into(),
    }
}

fn issue(key: &str, category: &str, priority: &str) -> String {
    format!(
        r#"{{"key":"{key}","fields":{{"summary":"T {key}","description":{{"type":"doc","version":1,"content":[{{"type":"paragraph","content":[{{"type":"text","text":"Fix "}},{{"type":"mention","attrs":{{"text":"@ada"}}}}]}},{{"type":"bulletList","content":[{{"type":"listItem","content":[{{"type":"paragraph","content":[{{"type":"text","text":"one"}}]}}]}}]}}]}},"status":{{"statusCategory":{{"key":"{category}"}}}},"labels":["bug"],"creator":{{"displayName":"Ada"}},"priority":{{"name":"{priority}"}},"created":"2026-10-01T10:00:00.000+0700","updated":"2026-10-02T00:00:00.000Z","parent":{{"key":"ENG-1"}},"issuelinks":[{{"type":{{"name":"Blocks"}},"inwardIssue":{{"key":"ENG-2"}}}},{{"type":{{"name":"Blocks"}},"outwardIssue":{{"key":"ENG-4"}}}},{{"type":{{"name":"Relates"}},"inwardIssue":{{"key":"ENG-3"}}}}]}}}}"#
    )
}

fn page(issues: &[String], next: Option<&str>) -> Vec<u8> {
    let token = next.map_or(String::new(), |token| {
        format!(r#","nextPageToken":"{token}""#)
    });
    format!(r#"{{"issues":[{}]{token}}}"#, issues.join(",")).into_bytes()
}

fn read(category: &str, priority: &str) -> Item {
    let bytes = page(&[issue("ENG-7", category, priority)], None);
    let mut once = Some(jira::parse(&bytes, 200).unwrap());
    jira::full(&source(), &mut |_| Ok(once.take().unwrap()))
        .unwrap()
        .items
        .remove(0)
}

#[test]
fn an_issue_becomes_an_item_with_the_lists_words() {
    let item = read("indeterminate", "High");
    assert_eq!(item.identifier, "ENG-7");
    assert_eq!(item.key.native_id, "ENG-7");
    assert_eq!(item.state, "in_progress");
    assert_eq!(item.priority, Some(1));
    assert_eq!(item.author.as_deref(), Some("Ada"));
    assert_eq!(item.labels, ["bug"]);
    assert_eq!(item.parent_id.as_deref(), Some("ENG-1"));
    assert_eq!(item.blocked_by, ["ENG-2"], "only inward `Blocks` links");
    assert_eq!(
        item.url.as_deref(),
        Some("https://acme.atlassian.net/browse/ENG-7")
    );
    assert_eq!(item.description.as_deref(), Some("Fix @ada\n- one\n"));
    assert_eq!(
        item.created_at.unwrap().to_rfc3339(),
        "2026-10-01T03:00:00+00:00",
        "an offset without a colon is read"
    );
    assert_eq!(
        item.updated_at.unwrap().to_rfc3339(),
        "2026-10-02T00:00:00+00:00"
    );
    assert!(item.pull_request.is_none());
}

#[test]
fn categories_and_priorities_map_to_the_lists_words() {
    assert_eq!(read("new", "Medium").state, "open");
    assert_eq!(read("done", "Medium").state, "closed");
    assert_eq!(read("new", "Highest").priority, Some(0));
    assert_eq!(read("new", "Medium").priority, Some(2));
    assert_eq!(read("new", "Lowest").priority, Some(4));
    assert_eq!(read("new", "Something else").priority, None);
}

#[test]
fn pages_are_followed_by_token_until_the_last() {
    let mut pages = vec![
        page(&[issue("ENG-1", "new", "Low")], Some("t1")),
        page(&[issue("ENG-2", "new", "Low")], None),
    ]
    .into_iter();
    let mut tokens = Vec::new();
    let listing = jira::full(&source(), &mut |after| {
        tokens.push(after);
        Ok(jira::parse(&pages.next().unwrap(), 200).unwrap())
    })
    .unwrap();
    assert_eq!(listing.items.len(), 2);
    assert!(listing.complete);
    assert_eq!(tokens, [None, Some("t1".to_owned())]);
}

#[test]
fn a_listing_past_the_cap_is_marked_incomplete() {
    let issues: Vec<String> = (0..100)
        .map(|n| issue(&format!("ENG-{n}"), "new", "Low"))
        .collect();
    let listing = jira::full(&source(), &mut |_| {
        Ok(jira::parse(&page(&issues, Some("more")), 200).unwrap())
    })
    .unwrap();
    assert!(!listing.complete);
    assert!(listing.items.len() >= jira::MAX_OPEN);
}

#[test]
fn bad_replies_are_typed_and_only_user_fixable_ones_need_the_user() {
    assert!(matches!(
        jira::parse(b"<html>", 200),
        Err(jira::Error::Json(_))
    ));
    assert!(matches!(
        jira::parse(b"<html>", 502),
        Err(jira::Error::Status(502))
    ));
    assert!(jira::Error::MissingAccount.needs_user());
    assert!(jira::Error::Authentication.needs_user());
    assert!(jira::Error::BadUrl.needs_user());
    assert!(!jira::Error::RateLimit.needs_user());
}

#[test]
fn only_an_https_host_is_a_site() {
    assert_eq!(
        jira::site_host(" https://Acme.Atlassian.net/ ").as_deref(),
        Some("acme.atlassian.net")
    );
    for bad in [
        "http://acme.atlassian.net",
        "acme.atlassian.net",
        "https://acme.atlassian.net/jira",
        "https://user@acme.atlassian.net",
        "https://acme.atlassian.net:8443",
        "https://localhost",
        "https://-bad.example.com",
        "",
    ] {
        assert_eq!(jira::site_host(bad), None, "{bad:?}");
    }
}

#[test]
fn base64_matches_the_standard_vectors() {
    for (plain, coded) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
        ("ada@acme.com:tok", "YWRhQGFjbWUuY29tOnRvaw=="),
    ] {
        assert_eq!(jira::base64(plain.as_bytes()), coded);
    }
}

#[test]
fn jira_has_its_own_provider_word_stand_in_and_is_read_only() {
    assert_eq!("jira".parse::<Provider>().unwrap(), Provider::Jira);
    assert_eq!(Provider::Jira.as_str(), "jira");
    assert!(Provider::Jira.is_read_only() && Provider::Linear.is_read_only());
    assert!(!Provider::Github.is_read_only());
    let key = ItemKey {
        source: source(),
        native_id: "ENG-9".into(),
    };
    assert_eq!(Item::stand_in(key.clone()).identifier, "ENG-9");
    assert_eq!(key.canonical().parse::<ItemKey>().unwrap(), key);
}
