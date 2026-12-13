//! One module per provider, each a unit struct implementing
//! [`Service`](super::service::Service). Ported from CodexBar
//! (<https://github.com/steipete/CodexBar>, MIT), which documents how each
//! service signs in and reports usage.

pub(super) mod anthropic;
pub(super) mod claude;
pub(super) mod codex;
pub(super) mod copilot;
pub(super) mod cursor;
pub(super) mod deepseek;
pub(super) mod gemini;
pub(super) mod grok;
pub(super) mod kimi;
pub(super) mod minimax;
pub(super) mod moonshot;
pub(super) mod openai;
pub(super) mod openrouter;
pub(super) mod siliconflow;
pub(super) mod zai;
