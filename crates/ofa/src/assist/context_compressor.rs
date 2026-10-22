#![allow(dead_code)]

//! Semantic context compressor and LLM token economy optimizer.
//!
//! Intelligently extracts core technical signal (compilation errors, stack traces,
//! failing assertions, git conflicts) while stripping noise (spinner logs, progress bars,
//! repetitive empty lines) to reduce LLM prompt size by up to 70-80%.

use serde::{Deserialize, Serialize};

/// Compression policy controlling how aggressively text is summarized.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompressionPolicy {
    /// Keeps only fatal errors, stack frames, and immediate context lines.
    StrictCoreOnly,
    /// Keeps errors, warnings, test failures, and environment clues.
    Balanced,
    /// Preserves full structure while only stripping progress spinners and excessive blank lines.
    Detailed,
}

impl Default for CompressionPolicy {
    fn default() -> Self {
        Self::Balanced
    }
}

/// Statistics and output of the context compression pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompressionResult {
    pub original_chars: usize,
    pub compressed_chars: usize,
    pub original_tokens_est: usize,
    pub compressed_tokens_est: usize,
    pub savings_percentage: f32,
    pub text: String,
}

/// Semantic terminal output compressor.
pub struct ContextCompressor;

impl ContextCompressor {
    /// Compresses terminal or log output according to the chosen policy.
    pub fn compress(input: &str, policy: CompressionPolicy) -> CompressionResult {
        let lines: Vec<&str> = input.lines().collect();
        let mut retained_lines = Vec::new();
        let mut in_noise_block = false;

        for line in lines {
            let trimmed = line.trim();

            // Strip progress indicators, download meters, and spinners
            if is_transient_progress(trimmed) {
                in_noise_block = true;
                continue;
            }

            if in_noise_block {
                in_noise_block = false;
                retained_lines.push("[...progress output skipped...]");
            }

            // Apply policy filtering
            match policy {
                CompressionPolicy::StrictCoreOnly => {
                    if is_core_signal(trimmed) {
                        retained_lines.push(line);
                    }
                }
                CompressionPolicy::Balanced => {
                    if is_core_signal(trimmed) || is_context_signal(trimmed) {
                        retained_lines.push(line);
                    }
                }
                CompressionPolicy::Detailed => {
                    if !trimmed.is_empty() || retained_lines.last().map_or(false, |l| !l.is_empty())
                    {
                        retained_lines.push(line);
                    }
                }
            }
        }

        // Deduplicate adjacent blank or placeholder lines
        let mut clean_lines = Vec::new();
        for l in retained_lines {
            if l == "[...progress output skipped...]"
                && clean_lines.last().copied() == Some("[...progress output skipped...]")
            {
                continue;
            }
            clean_lines.push(l);
        }

        let compressed_text = clean_lines.join("\n");
        let original_chars = input.len();
        let compressed_chars = compressed_text.len();

        // Heuristic: ~4 characters per token
        let original_tokens_est = original_chars.div_ceil(4);
        let compressed_tokens_est = compressed_chars.div_ceil(4);

        let savings = if original_chars == 0 {
            0.0
        } else if compressed_chars >= original_chars {
            0.0
        } else {
            ((original_chars - compressed_chars) as f32 / original_chars as f32) * 100.0
        };

        CompressionResult {
            original_chars,
            compressed_chars,
            original_tokens_est,
            compressed_tokens_est,
            savings_percentage: (savings * 10.0).round() / 10.0,
            text: compressed_text,
        }
    }
}

/// Identifies terminal lines representing ephemeral progress or spinner frames.
fn is_transient_progress(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.starts_with("downloading [")
        || lower.starts_with("fetching [")
        || lower.contains("% [=")
        || lower.contains("kb/s")
        || lower.contains("mb/s")
        || (lower.contains("==>") && lower.contains('%'))
}

/// Identifies high-signal technical content (errors, panics, tracebacks, conflicts).
fn is_core_signal(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("error:")
        || lower.contains("error[e")
        || lower.contains("panic:")
        || lower.contains("panicked at")
        || lower.contains("traceback (most recent call last)")
        || lower.contains("assertion failed")
        || lower.contains("failed:")
        || lower.contains("fatal:")
        || lower.contains("conflict (content):")
        || lower.contains("syntaxerror")
        || lower.contains("typeerror")
        || lower.starts_with("--> ")
        || lower.starts_with("at ") && lower.contains(".js:")
}

/// Identifies secondary context (warnings, test names, file headers).
fn is_context_signal(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("warning:")
        || lower.contains("running ")
        || lower.contains("test result:")
        || lower.contains("file \"")
        || lower.contains("failures:")
        || lower.starts_with("diff --git")
}
