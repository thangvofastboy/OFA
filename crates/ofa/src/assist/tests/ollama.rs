#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::assist::ollama::*;
use core::prelude::v1::test;

#[test]
fn ollama_endpoint_url_and_request_formatting() {
    let endpoint = OllamaEndpoint::new("http://localhost:11434/", "deepseek-coder");
    assert_eq!(
        endpoint.generate_url(),
        "http://localhost:11434/api/generate"
    );
    assert_eq!(endpoint.tags_url(), "http://localhost:11434/api/tags");

    let req = endpoint.make_request("Write a quicksort in Rust");
    assert_eq!(req.model, "deepseek-coder");
    assert_eq!(req.prompt, "Write a quicksort in Rust");
    assert!(!req.stream);
}

#[test]
fn ollama_parses_model_tags() {
    let json = r#"{
        "models": [
            {
                "name": "qwen2.5-coder:latest",
                "modified_at": "2026-10-22T00:00:00Z",
                "size": 4700000000
            }
        ]
    }"#;
    let tags = OllamaEndpoint::parse_tags(json).expect("valid tags json");
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].name, "qwen2.5-coder:latest");
    assert_eq!(tags[0].size, 4700000000);
}
