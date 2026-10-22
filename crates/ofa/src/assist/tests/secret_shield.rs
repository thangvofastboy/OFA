use crate::assist::secret_shield::*;
use core::prelude::v1::test;

#[test]
fn masks_aws_and_github_tokens() {
    let raw = "Configuring AWS key AKIAIOSFODNN7EXAMPLE and token ghp_1234567890abcdef1234567890abcdef1234";
    let (masked, hits) = mask_secrets(raw);

    assert_eq!(hits.len(), 2);
    assert!(!masked.contains("AKIAIOSFODNN7EXAMPLE"));
    assert!(!masked.contains("ghp_1234567890abcdef"));
    assert_eq!(
        masked,
        "Configuring AWS key [REDACTED_SECRET] and token [REDACTED_SECRET]"
    );
}

#[test]
fn masks_private_keys_and_leaves_safe_text() {
    let raw_key = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAA=\n-----END OPENSSH PRIVATE KEY-----";
    let (masked, hits) = mask_secrets(raw_key);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].category, "Private Key");
    assert!(masked.contains("[REDACTED_SECRET]"));

    let safe_text = "cargo test --release -p ofa";
    let (unchanged, hits_safe) = mask_secrets(safe_text);
    assert_eq!(unchanged, safe_text);
    assert!(hits_safe.is_empty());
}
