#![allow(dead_code)]

//! Real-time secret and API key leakage shield for terminal output and git commits.

const REDACTED: &str = "[REDACTED_SECRET]";

const TOKEN_PREFIXES: [&str; 8] = [
    "AKIA",        // AWS Access Key ID
    "ghp_",        // GitHub Personal Access Token
    "gho_",        // GitHub OAuth Token
    "ghs_",        // GitHub Server Token
    "github_pat_", // GitHub Fine-grained PAT
    "sk-",         // OpenAI API Key
    "xoxb-",       // Slack Bot Token
    "xoxp-",       // Slack User Token
];

const PRIVATE_KEY_HEADER: &str = "-----BEGIN ";
const PRIVATE_KEY_FOOTER: &str = " PRIVATE KEY-----";

/// A detected secret hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretHit {
    pub category: String,
    pub match_preview: String,
}

/// Scans and masks high-entropy secrets in text. Returns redacted text and list of secrets detected.
pub fn mask_secrets(input: &str) -> (String, Vec<SecretHit>) {
    let mut hits = Vec::new();
    let mut masked_lines = Vec::new();

    for line in input.lines() {
        if line.contains(PRIVATE_KEY_HEADER) && line.contains(PRIVATE_KEY_FOOTER) {
            hits.push(SecretHit {
                category: "Private Key".to_string(),
                match_preview: "-----BEGIN...".to_string(),
            });
            masked_lines.push(REDACTED.to_string());
            continue;
        }

        let mut words = Vec::new();
        for word in line.split(' ') {
            let mut matched = false;
            for prefix in &TOKEN_PREFIXES {
                if let Some(idx) = word.find(prefix) {
                    let token_candidate = &word[idx..];
                    // Tokens must be at least 16 chars or have a clear delimiter
                    if token_candidate.len() >= 16
                        || prefix == &"sk-" && token_candidate.len() >= 20
                    {
                        hits.push(SecretHit {
                            category: format!("Token ({})", prefix),
                            match_preview: format!(
                                "{}...",
                                &token_candidate[..prefix.len().min(token_candidate.len())]
                            ),
                        });
                        words.push(REDACTED.to_string());
                        matched = true;
                        break;
                    }
                }
            }
            if !matched {
                words.push(word.to_string());
            }
        }
        masked_lines.push(words.join(" "));
    }

    let result = if input.ends_with('\n') {
        masked_lines.join("\n") + "\n"
    } else {
        masked_lines.join("\n")
    };

    (result, hits)
}
